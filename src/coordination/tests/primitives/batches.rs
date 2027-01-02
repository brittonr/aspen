use super::super::*;

#[test]
fn local_stale_reads_are_labeled_and_cannot_authorize_mutations() {
    // r[verify molten.coordination.read_consistency_modes]
    // r[verify molten.coordination.local_stale_boundaries]
    let mut runtime = runtime();
    let endpoint = fixture_ref("endpoint-stale");
    let evidence = fixture_ref("evidence-stale");
    let register = request(
        Service(SERVICE_REGISTRY),
        Op(OP_REGISTER),
        "svc:stale",
        Session("registrar"),
        LOCAL_STALE_REGISTER_SEQUENCE,
        Some(record("endpoint", vec![string(&endpoint), string(&evidence)])),
    );
    let register = apply_coordination_request(&mut runtime, &register).expect("register");
    assert_eq!(register.receipt.decision, "pass");

    let (auth, resources, policies) = refs();
    let local_stale_read = coordination_request_value(&ControlRequestInput {
        service: SERVICE_REGISTRY.to_string(),
        operation: OP_READ.to_string(),
        key: "svc:stale".to_string(),
        client_session: "reader".to_string(),
        operation_id_ref: fixture_ref("local-stale-read"),
        read_consistency_mode: READ_CONSISTENCY_LOCAL_STALE.to_string(),
        payload: None,
        authority_refs: auth.clone(),
        resource_refs: resources.clone(),
        policy_refs: policies.clone(),
    })
    .expect("local stale read request");
    let read = apply_coordination_request(&mut runtime, &local_stale_read).expect("local stale read");
    assert_eq!(read.receipt.decision, "pass");
    assert_eq!(read.receipt.read_consistency_mode, READ_CONSISTENCY_LOCAL_STALE);
    assert_eq!(read.assertions[0].read_consistency_mode, READ_CONSISTENCY_LOCAL_STALE);
    assert_eq!(receipt_check(&read.receipt.value, "local-stale-non-authoritative").as_deref(), Some("pass"));
    assert_eq!(receipt_check(&read.receipt.value, "committed-state-bound").as_deref(), Some("diagnostic"));

    let stale_mutation = coordination_request_value(&ControlRequestInput {
        service: SERVICE_LOCK.to_string(),
        operation: OP_ACQUIRE.to_string(),
        key: "resource:stale".to_string(),
        client_session: "owner".to_string(),
        operation_id_ref: fixture_ref("local-stale-mutation"),
        read_consistency_mode: READ_CONSISTENCY_LOCAL_STALE.to_string(),
        payload: None,
        authority_refs: auth,
        resource_refs: resources,
        policy_refs: policies,
    })
    .expect("stale mutation request");
    let denied = apply_coordination_request(&mut runtime, &stale_mutation).expect("stale mutation denied");
    assert_eq!(denied.receipt.decision, "deny");
    assert!(denied.receipt.diagnostics.join(";").contains("local-stale"));
}

pub(in super::super) fn receipt_check(receipt: &PackedValue, name: &str) -> Option<String> {
    let fields = simple_record(receipt, "coordination-receipt-v2", COORDINATION_RECEIPT_FIELD_COUNT).expect("fields");
    parse_checks(&fields[12])
        .expect("receipt checks")
        .into_iter()
        .find_map(|(check, status)| (check == name).then_some(status))
}

pub(in super::super) struct RequestLabel<'a>(pub(in super::super) &'a str);
pub(in super::super) struct ReadMode<'a>(pub(in super::super) &'a str);

pub(in super::super) fn mode_request(
    service: Service,
    operation: Op,
    key: &str,
    label: RequestLabel<'_>,
    mode: ReadMode<'_>,
) -> PackedValue {
    let (auth, resources, policies) = refs();
    coordination_request_value(&ControlRequestInput {
        service: service.0.to_string(),
        operation: operation.0.to_string(),
        key: key.to_string(),
        client_session: format!("session:{}", label.0),
        operation_id_ref: fixture_ref(label.0),
        read_consistency_mode: mode.0.to_string(),
        payload: None,
        authority_refs: auth,
        resource_refs: resources,
        policy_refs: policies,
    })
    .expect("coordination request")
}

#[test]
fn in_process_runtime_admits_local_committed_and_denies_linearizable() {
    // r[verify molten.coordination.read_consistency_modes]
    // r[verify molten.coordination.local_stale_boundaries]
    const UNSUPPORTED: &str = crate::quorum::IN_PROCESS_REGISTRY_LINEARIZABLE_UNSUPPORTED;
    let mut runtime = runtime();
    let committed = mode_request(
        Service(SERVICE_LOCK),
        Op(OP_ACQUIRE),
        "resource:committed",
        RequestLabel("committed-acquire"),
        ReadMode(LOCAL_COMMITTED),
    );
    let committed = apply_coordination_request(&mut runtime, &committed).expect("local-committed acquire");
    assert_eq!(committed.receipt.decision, "pass");
    assert!(committed.token.is_some());
    assert!(committed.raft_commit_ref.is_some());

    let before = snapshot_from_state(&runtime.state).expect("before").state_ref;
    for (label, mode, boundary) in [
        ("linearizable-acquire", READ_CONSISTENCY_LINEARIZABLE, UNSUPPORTED),
        ("stale-acquire", READ_CONSISTENCY_LOCAL_STALE, "local-stale"),
    ] {
        let request =
            mode_request(Service(SERVICE_LOCK), Op(OP_ACQUIRE), "resource:other", RequestLabel(label), ReadMode(mode));
        let denied = apply_coordination_request(&mut runtime, &request).expect("protected acquire");
        assert_eq!(denied.receipt.decision, "deny", "{mode}");
        assert!(denied.token.is_none(), "{mode}");
        assert!(denied.receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains(boundary)), "{mode}");
        assert_eq!(snapshot_from_state(&runtime.state).expect("after").state_ref, before, "{mode}");
    }

    let register = request(
        Service(SERVICE_REGISTRY),
        Op(OP_REGISTER),
        "svc:committed",
        Session("registrar"),
        1,
        Some(record("endpoint", vec![string(fixture_ref("endpoint")), string(fixture_ref("evidence"))])),
    );
    assert_eq!(apply_coordination_request(&mut runtime, &register).expect("register").receipt.decision, "pass");
    let read = mode_request(
        Service(SERVICE_REGISTRY),
        Op(OP_READ),
        "svc:committed",
        RequestLabel("committed-read"),
        ReadMode(LOCAL_COMMITTED),
    );
    let read = apply_coordination_request(&mut runtime, &read).expect("local-committed read");
    assert_eq!(read.receipt.decision, "pass");
    assert_eq!(receipt_check(&read.receipt.value, "committed-state-bound").as_deref(), Some("pass"));
    assert_eq!(read.raft_read_receipt.as_ref().expect("registry read").decision, "pass");
    assert_eq!(read.assertions[0].read_consistency_mode, LOCAL_COMMITTED);

    let linearizable = mode_request(
        Service(SERVICE_REGISTRY),
        Op(OP_READ),
        "svc:committed",
        RequestLabel("linearizable-read"),
        ReadMode(READ_CONSISTENCY_LINEARIZABLE),
    );
    let linearizable = apply_coordination_request(&mut runtime, &linearizable).expect("linearizable read");
    assert_eq!(linearizable.receipt.decision, "deny");
    assert!(linearizable.assertions.is_empty());
    assert_ne!(receipt_check(&linearizable.receipt.value, "committed-state-bound").as_deref(), Some("pass"));
    assert!(linearizable.receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains(UNSUPPORTED)));
}

const LOCAL_COMMITTED: &str = READ_CONSISTENCY_LOCAL_COMMITTED;

#[test]
fn batch_envelopes_apply_deterministically_and_deny_invalid_batches() {
    // r[verify molten.coordination.batched_control_plane_operations]
    let mut batch_runtime = runtime();
    let initial_state = snapshot_from_state(&batch_runtime.state).expect("initial snapshot");
    let enqueue = request(
        Service(SERVICE_QUEUE),
        Op(OP_ENQUEUE),
        "queue:batch",
        Session("producer"),
        BATCH_ENQUEUE_SEQUENCE,
        Some(record("item", vec![string("batch-one")])),
    );
    let read =
        request(Service(SERVICE_QUEUE), Op(OP_READ), "queue:batch", Session("reader"), BATCH_READ_SEQUENCE, None);
    let batch = coordination_batch_envelope_value(&ControlBatchEnvelopeInput {
        batch_id_ref: fixture_ref("batch-pass"),
        compare_state_ref: Some(initial_state.state_ref.clone()),
        requests: vec![enqueue.clone(), read],
        policy_refs: vec![fixture_ref("batch-policy")],
    })
    .expect("batch envelope");
    assert_eq!(artifact_kind(&batch), "coordination-batch-envelope");
    let applied = apply_coordination_batch(&mut batch_runtime, &batch).expect("apply batch");
    assert_eq!(applied.decision, "pass");
    assert_eq!(applied.results.len(), BATCH_EXPECTED_RESULTS);
    assert_eq!(batch_runtime.state.queues.get("queue:batch").expect("queue")[QUEUE_FRONT_INDEX], "batch-one");

    let mut duplicate_runtime = runtime();
    let before_duplicate = snapshot_from_state(&duplicate_runtime.state).expect("before duplicate");
    let duplicate_batch = coordination_batch_envelope_value(&ControlBatchEnvelopeInput {
        batch_id_ref: fixture_ref("batch-duplicate"),
        compare_state_ref: Some(before_duplicate.state_ref.clone()),
        requests: vec![enqueue.clone(), enqueue],
        policy_refs: vec![fixture_ref("batch-policy")],
    })
    .expect("duplicate batch");
    let duplicate = apply_coordination_batch(&mut duplicate_runtime, &duplicate_batch).expect("duplicate batch deny");
    assert_eq!(duplicate.decision, "deny");
    assert!(duplicate.results.is_empty());
    assert_eq!(
        snapshot_from_state(&duplicate_runtime.state).expect("after duplicate").state_ref,
        before_duplicate.state_ref
    );

    let stale_compare_batch = coordination_batch_envelope_value(&ControlBatchEnvelopeInput {
        batch_id_ref: fixture_ref("batch-stale-compare"),
        compare_state_ref: Some(fixture_ref("stale-state")),
        requests: vec![request(
            Service(SERVICE_QUEUE),
            Op(OP_ENQUEUE),
            "queue:stale-compare",
            Session("producer"),
            STALE_COMPARE_SEQUENCE,
            Some(record("item", vec![string("stale")])),
        )],
        policy_refs: vec![fixture_ref("batch-policy")],
    })
    .expect("stale compare batch");
    let stale_compare =
        apply_coordination_batch(&mut duplicate_runtime, &stale_compare_batch).expect("stale compare deny");
    assert_eq!(stale_compare.decision, "deny");
    assert!(stale_compare.results.is_empty());
}

#[test]
fn semaphore_rate_election_barrier_and_registry_primitives_are_deterministic() {
    // r[verify molten.coordination_state_machine_proof.primitive_transition_cores]
    // r[verify molten.coordination_state_machine_proof.transition_matrix_tests]
    let mut runtime = runtime();
    let mut run = |svc: Service, op: Op, key: &str, sess: Session<'_>, seq: u64| {
        apply_coordination_request(&mut runtime, &request(svc, op, key, sess, seq, None)).expect("primitive request")
    };
    let first = run(Service(SERVICE_SEMAPHORE), Op(OP_ACQUIRE), "sem:test", Session("a"), 1);
    let second = run(Service(SERVICE_SEMAPHORE), Op(OP_ACQUIRE), "sem:test", Session("b"), 2);
    let exhausted = run(Service(SERVICE_SEMAPHORE), Op(OP_ACQUIRE), "sem:test", Session("c"), 3);
    assert_eq!((first.receipt.decision.as_str(), second.receipt.decision.as_str()), ("pass", "pass"));
    assert_eq!(exhausted.receipt.decision, "deny");
    assert!(exhausted.receipt.diagnostics.join(";").contains("semaphore exhausted"));
    let rate_a = run(Service(SERVICE_RATE_LIMIT), Op(OP_ACQUIRE), "rate:test", Session("a"), 4);
    let rate_b = run(Service(SERVICE_RATE_LIMIT), Op(OP_ACQUIRE), "rate:test", Session("b"), 5);
    let rate_c = run(Service(SERVICE_RATE_LIMIT), Op(OP_ACQUIRE), "rate:test", Session("c"), 6);
    assert_eq!(
        (rate_a.receipt.decision.as_str(), rate_b.receipt.decision.as_str(), rate_c.receipt.decision.as_str()),
        ("pass", "pass", "deny")
    );
    let elect = run(Service(SERVICE_ELECTION), Op(OP_ELECT), "election:test", Session("leader"), 7);
    assert_eq!(elect.receipt.decision, "pass");
    assert!(elect.token.is_some());
    let barrier_wait = run(Service(SERVICE_BARRIER), Op(OP_ARRIVE), "barrier:test", Session("a"), 8);
    let barrier_release = run(Service(SERVICE_BARRIER), Op(OP_ARRIVE), "barrier:test", Session("b"), 9);
    assert_eq!(
        (barrier_wait.receipt.decision.as_str(), barrier_release.receipt.decision.as_str()),
        ("pass", "pass")
    );
    assert!(runtime.state.barriers.get("barrier:test").expect("barrier").is_released);
}

// r[verify molten.coordination.rate_limit_semaphore]
#[test]
fn rate_limit_is_a_per_key_quota_that_later_operations_do_not_reset() {
    let mut runtime = runtime();
    let quota = runtime.manifest.max_rate_acquisitions;
    let mut sequence = 0;
    let mut acquire = |runtime: &mut CoordinationRuntime, key: &str, label: &str, decision: &str| {
        let request_value = request(
            Service(SERVICE_RATE_LIMIT),
            Op(OP_ACQUIRE),
            key,
            Session(label),
            next_trace_sequence(&mut sequence),
            None,
        );
        if decision == COORDINATION_DECISION_DENY {
            apply_generated_denial(runtime, &request_value, "rate-limit quota exhausted; it does not reset");
        } else {
            apply_generated_request(runtime, &request_value, decision);
        }
    };
    for index in 0..quota {
        acquire(&mut runtime, "rate:quota", &format!("quota-{index}"), COORDINATION_DECISION_PASS);
    }
    acquire(&mut runtime, "rate:quota", "quota-over", COORDINATION_DECISION_DENY);
    // Later committed operations on another key do not reset the exhausted key, and that key has
    // its own full quota.
    for index in 0..quota {
        acquire(&mut runtime, "rate:other", &format!("other-{index}"), COORDINATION_DECISION_PASS);
    }
    acquire(&mut runtime, "rate:quota", "quota-after", COORDINATION_DECISION_DENY);
    assert_eq!(runtime.state.rates.get("rate:quota"), Some(&quota));
}
