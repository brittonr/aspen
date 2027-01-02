//! Crash-safety, persistence-ordering, and fail-closed halt unit tests for
//! [`crate::member::looping::NodeDriver`].

#[test]
fn persist_hard_state_failure_emits_zero_send_envelopes_and_halts_replica() -> Result<(), String> {
    let store = super::FaultStore::new(true);
    let transport = super::RecordingTransport::new();
    let sm = std::sync::Arc::new(super::FaultStateMachine::new(None));
    let mut driver = super::harness::test_driver(store, transport, sm)?;

    let vote_req = molten_raft_core::model::ReplicaMessageEnvelope {
        group_binding_ref: driver.replica.profile.group_binding_ref.clone(),
        service_generation: crate::member::SERVICE_GENERATION,
        from: "node-b".to_owned(),
        to: "node-a".to_owned(),
        message: molten_raft_core::model::Message::RequestVote {
            term: 1,
            candidate_id: "node-b".to_owned(),
            last_log_index: 0,
            last_log_term: 0,
            config_epoch: crate::member::CONFIG_EPOCH,
            fencing_epoch: crate::member::FENCING_EPOCH,
        },
    };
    driver.step(molten_raft_core::model::ReplicaEvent::Message { envelope: vote_req });

    assert_eq!(
        driver.transport.sent_count(),
        0,
        "Raft §5.2 violation: must NEVER send VoteResponse when PersistHardState fails"
    );
    assert_eq!(driver.replica.current_term, 0, "replica term must not advance on failed persistence");
    assert!(driver.replica.voted_for.is_none(), "replica voted_for must not advance on failed persistence");
    assert!(driver.storage_halted.is_some(), "driver must enter storage_halted fenced state");

    driver.store.fail_hard_state.store(false, std::sync::atomic::Ordering::Release);
    driver.on_tick();
    assert_eq!(driver.transport.sent_count(), 0);
    Ok(())
}

#[test]
fn state_machine_apply_error_and_missing_payload_halt_without_advancing_last_applied() -> Result<(), String> {
    let store = super::FaultStore::new(false);
    let transport = super::RecordingTransport::new();
    let sm = std::sync::Arc::new(super::FaultStateMachine::new(Some(2)));
    let mut driver = super::harness::test_driver(store, transport, sm)?;

    let payload1 = b"cmd-one".to_vec();
    let payload2 = b"cmd-two".to_vec();
    let cmd1_ref = crate::naming::content_ref_bytes(&payload1);
    let cmd2_ref = crate::naming::content_ref_bytes(&payload2);
    driver.payloads.insert(cmd1_ref.clone(), payload1);
    driver.payloads.insert(cmd2_ref.clone(), payload2);

    let entries = vec![
        molten_raft_core::model::ReplicatedEntry {
            index: 1,
            term: 1,
            request_ref: crate::naming::labeled_ref(crate::naming::RefDomain("req"), "1"),
            command_ref: cmd1_ref,
            command_schema_ref: crate::naming::labeled_ref(crate::naming::RefDomain("schema"), "test.cmd.v1"),
        },
        molten_raft_core::model::ReplicatedEntry {
            index: 2,
            term: 1,
            request_ref: crate::naming::labeled_ref(crate::naming::RefDomain("req"), "2"),
            command_ref: cmd2_ref,
            command_schema_ref: crate::naming::labeled_ref(crate::naming::RefDomain("schema"), "test.cmd.v1"),
        },
    ];

    assert!(
        crate::member::looping::apply::committed_entries(&mut driver, &entries).is_err(),
        "apply error at index 2 must fail closed"
    );
    assert!(driver.apply_halted.is_some(), "driver must set apply_halted");
    assert_eq!(driver.applied_commits, 1);
    assert_eq!(driver.verified_last_applied, 1);
    assert_eq!(driver.replica.last_applied, 1);
    let last_persisted = driver
        .store
        .records
        .lock()
        .map_err(|_| "lock poisoned".to_owned())?
        .saved_hard_states
        .last()
        .cloned()
        .ok_or_else(|| "hard state persisted for entry 1".to_owned())?;
    assert_eq!(last_persisted.last_applied, 1);

    let mut driver_b = super::harness::test_driver(
        super::FaultStore::new(false),
        super::RecordingTransport::new(),
        std::sync::Arc::new(super::FaultStateMachine::new(None)),
    )?;
    let missing_entry = molten_raft_core::model::ReplicatedEntry {
        index: 1,
        term: 1,
        request_ref: crate::naming::labeled_ref(crate::naming::RefDomain("req"), "missing"),
        command_ref: crate::naming::labeled_ref(crate::naming::RefDomain("cmd"), "not-in-payloads"),
        command_schema_ref: crate::naming::labeled_ref(crate::naming::RefDomain("schema"), "test.cmd.v1"),
    };
    assert!(
        crate::member::looping::apply::committed_entries(&mut driver_b, &[missing_entry]).is_err(),
        "missing payload must halt apply"
    );
    assert!(driver_b.apply_halted.is_some());
    assert_eq!(driver_b.applied_commits, 0);
    assert_eq!(driver_b.replica.last_applied, 0);
    assert_eq!(driver_b.verified_last_applied, 0);
    Ok(())
}

fn single_entry_append_envelope(
    group_binding_ref: String,
    entry: molten_raft_core::model::ReplicatedEntry,
) -> molten_raft_core::model::ReplicaMessageEnvelope {
    molten_raft_core::model::ReplicaMessageEnvelope {
        group_binding_ref,
        service_generation: crate::member::SERVICE_GENERATION,
        from: "node-b".to_owned(),
        to: "node-a".to_owned(),
        message: molten_raft_core::model::Message::AppendEntries {
            term: 1,
            leader_id: "node-b".to_owned(),
            prev_log_index: 0,
            prev_log_term: 0,
            entries: vec![entry],
            leader_commit: 1,
            config_epoch: crate::member::CONFIG_EPOCH,
            fencing_epoch: crate::member::FENCING_EPOCH,
        },
    }
}

#[test]
fn higher_term_append_entries_persists_entries_before_hard_state_and_halts_on_entry_failure() -> Result<(), String> {
    let payload = b"cmd-ordered".to_vec();
    let cmd_ref = crate::naming::content_ref_bytes(&payload);
    let entry = molten_raft_core::model::ReplicatedEntry {
        index: 1,
        term: 1,
        request_ref: crate::naming::labeled_ref(crate::naming::RefDomain("req"), "ordered-1"),
        command_ref: cmd_ref.clone(),
        command_schema_ref: crate::naming::labeled_ref(crate::naming::RefDomain("schema"), "test.cmd.v1"),
    };

    // Case A: persist_entries MUST execute strictly BEFORE save_hard_state.
    let mut driver_ok = super::harness::test_driver(
        super::FaultStore::new(false),
        super::RecordingTransport::new(),
        std::sync::Arc::new(super::FaultStateMachine::new(None)),
    )?;
    driver_ok.payloads.insert(cmd_ref.clone(), payload.clone());
    let append_ok = single_entry_append_envelope(driver_ok.replica.profile.group_binding_ref.clone(), entry.clone());
    driver_ok.step(molten_raft_core::model::ReplicaEvent::Message { envelope: append_ok });
    assert!(driver_ok.storage_halted.is_none(), "healthy persist must not halt");
    let ops = driver_ok.store.records.lock().map_err(|_| "records lock poisoned".to_owned())?.op_log.clone();
    let entries_pos = ops.iter().position(|op| *op == "persist_entries").ok_or("expected persist_entries")?;
    let hard_pos = ops.iter().position(|op| *op == "save_hard_state").ok_or("expected save_hard_state")?;
    assert!(entries_pos < hard_pos, "persist_entries must execute BEFORE save_hard_state (observed: {ops:?})");

    // Case B: Failure in persist_entries aborts BEFORE save_hard_state with zero Send frames.
    let mut driver_fail = super::harness::test_driver(
        super::FaultStore::failing_entries(),
        super::RecordingTransport::new(),
        std::sync::Arc::new(super::FaultStateMachine::new(None)),
    )?;
    driver_fail.payloads.insert(cmd_ref, payload);
    let append_fail = single_entry_append_envelope(driver_fail.replica.profile.group_binding_ref.clone(), entry);
    driver_fail.step(molten_raft_core::model::ReplicaEvent::Message { envelope: append_fail });
    let saved = driver_fail.store.records.lock().map_err(|_| "records lock".to_owned())?;
    assert!(saved.saved_hard_states.is_empty(), "save_hard_state must NOT run when persist_entries fails");
    assert_eq!(driver_fail.transport.sent_count(), 0);
    assert_eq!(driver_fail.replica.current_term, 0);
    assert_eq!(driver_fail.replica.commit_index, 0);
    assert!(driver_fail.storage_halted.is_some());
    Ok(())
}
