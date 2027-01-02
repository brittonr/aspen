#![cfg(test)]

use super::*;

pub(super) fn recovery_entry(index: u64) -> ReplicatedEntry {
    ReplicatedEntry {
        index,
        term: 1,
        request_ref: super::tests::test_ref(&format!("recovery-request-{index}")),
        command_ref: super::tests::test_ref(&format!("recovery-command-{index}")),
        command_schema_ref: super::tests::test_ref("recovery-schema"),
    }
}

pub(super) fn recovery_report(position: molten_raft_core::model::LogPosition) -> ReplicaMessageEnvelope {
    let group = super::tests::active_group();
    let state = super::tests::started_state(&group, super::tests::NODE_A);
    debug_assert!(!state.profile.group_binding_ref.is_empty());
    debug_assert!(!group.binding_ref.is_empty());
    ReplicaMessageEnvelope {
        group_binding_ref: state.profile.group_binding_ref,
        service_generation: state.profile.service_generation,
        from: super::tests::NODE_A.to_string(),
        to: NODE_B.to_string(),
        message: Message::RecoveryReport {
            term: position.term,
            peer_id: super::tests::NODE_A.to_string(),
            round_ref: super::tests::test_ref("recovery-round"),
            observation_ref: super::tests::test_ref("recovery-observation"),
            from_index: 1,
            last_log_index: position.index,
            commit_index: position.index,
            entries: (1..=position.index.min(MAX_REPLICA_MESSAGE_ENTRIES as u64)).map(recovery_entry).collect(),
            snapshot: None,
            config_epoch: state.membership.config_epoch,
            fencing_epoch: state.profile.fencing_epoch,
        },
    }
}
/// Deliberately bypasses the encoder validator to exercise untrusted wire input.
pub(super) fn unchecked_recovery_report_bytes(envelope: &ReplicaMessageEnvelope) -> Vec<u8> {
    let Message::RecoveryReport {
        term,
        peer_id,
        round_ref,
        observation_ref,
        from_index,
        last_log_index,
        commit_index,
        entries,
        snapshot,
        config_epoch,
        fencing_epoch,
    } = &envelope.message
    else {
        panic!("report fixture")
    };
    let message = crate::codec::record("recovery-report", vec![
        crate::codec::u64_value(*term),
        crate::codec::string(peer_id),
        crate::codec::string(round_ref),
        crate::codec::string(observation_ref),
        crate::codec::u64_value(*from_index),
        crate::codec::u64_value(*last_log_index),
        crate::codec::u64_value(*commit_index),
        crate::codec::sequence(
            entries
                .iter()
                .map(|entry| {
                    crate::codec::record("raft-replicated-entry-v1", vec![
                        crate::codec::string(RAFT_REPLICATED_ENTRY_SCHEMA),
                        crate::codec::u64_value(entry.index),
                        crate::codec::u64_value(entry.term),
                        crate::codec::string(&entry.request_ref),
                        crate::codec::string(&entry.command_ref),
                        crate::codec::string(&entry.command_schema_ref),
                    ])
                })
                .collect(),
        ),
        snapshot.as_deref().map_or_else(
            || crate::codec::record("none", Vec::new()),
            |snapshot| crate::codec::record("some", vec![durability::snapshot_value(snapshot)]),
        ),
        crate::codec::u64_value(*config_epoch),
        crate::codec::u64_value(*fencing_epoch),
    ]);
    debug_assert!(!envelope.group_binding_ref.is_empty());
    debug_assert!(!peer_id.is_empty());
    crate::codec::canonical_bytes(&crate::codec::record("raft-message-envelope-v1", vec![
        crate::codec::string(RAFT_MESSAGE_ENVELOPE_SCHEMA),
        crate::codec::string(&envelope.group_binding_ref),
        crate::codec::u64_value(envelope.service_generation),
        crate::codec::string(&envelope.from),
        crate::codec::string(&envelope.to),
        message,
    ]))
    .expect("unchecked canonical bytes")
}

#[test]
pub(super) fn recovery_query_decoder_requires_boolean_barrier_flag_and_exact_arity() {
    let envelope = recovery_report(molten_raft_core::model::LogPosition { term: 0, index: 0 });
    for malformed_flag in [
        Some(crate::codec::u64_value(1)),
        Some(crate::codec::string("true")),
        None,
    ] {
        let mut fields = vec![
            crate::codec::u64_value(0),
            crate::codec::string(&envelope.from),
            crate::codec::string(super::tests::test_ref("recovery-round")),
            crate::codec::u64_value(1),
        ];
        if let Some(flag) = malformed_flag {
            fields.push(flag);
        }
        fields.extend([crate::codec::u64_value(1), crate::codec::u64_value(1)]);
        let bytes = crate::codec::canonical_bytes(&crate::codec::record("raft-message-envelope-v1", vec![
            crate::codec::string(RAFT_MESSAGE_ENVELOPE_SCHEMA),
            crate::codec::string(&envelope.group_binding_ref),
            crate::codec::u64_value(envelope.service_generation),
            crate::codec::string(&envelope.from),
            crate::codec::string(&envelope.to),
            crate::codec::record("recovery-query", fields),
        ]))
        .expect("malformed query canonical bytes");
        assert!(parse_replica_message(&bytes).is_err(), "barrier flag must be present and boolean");
    }
}

#[test]
pub(super) fn recovery_barrier_rejects_zero_term_on_encode_and_decode() {
    let mut envelope = recovery_report(molten_raft_core::model::LogPosition { term: 0, index: 0 });
    let round_ref = super::tests::test_ref("zero-term-barrier-round");
    envelope.message = Message::RecoveryQuery {
        term: 0,
        requester_id: envelope.from.clone(),
        round_ref: round_ref.clone(),
        from_index: 1,
        is_barrier: true,
        config_epoch: 1,
        fencing_epoch: 1,
    };
    assert!(replica_message(&envelope).is_err());
    let bytes = crate::codec::canonical_bytes(&crate::codec::record("raft-message-envelope-v1", vec![
        crate::codec::string(RAFT_MESSAGE_ENVELOPE_SCHEMA),
        crate::codec::string(&envelope.group_binding_ref),
        crate::codec::u64_value(envelope.service_generation),
        crate::codec::string(&envelope.from),
        crate::codec::string(&envelope.to),
        crate::codec::record("recovery-query", vec![
            crate::codec::u64_value(0),
            crate::codec::string(&envelope.from),
            crate::codec::string(&round_ref),
            crate::codec::u64_value(1),
            crate::codec::true_value(),
            crate::codec::u64_value(1),
            crate::codec::u64_value(1),
        ]),
    ]))
    .expect("unchecked zero-term barrier bytes");
    assert!(parse_replica_message(&bytes).is_err());
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
pub(super) fn a_rebuild_notice_round_trips_and_one_naming_no_entry_is_refused() {
    let mut envelope = recovery_report(molten_raft_core::model::LogPosition { term: 2, index: 0 });
    let notice = |acknowledged_index, acknowledged_term| Message::RebuildRequired {
        term: 2,
        leader_id: super::tests::NODE_A.to_string(),
        acknowledged_index,
        acknowledged_term,
        config_epoch: envelope.message.config_epoch(),
        fencing_epoch: envelope.message.fencing_epoch(),
    };
    let valid = notice(3, 1);
    let refused = [notice(0, 1), notice(3, 0), notice(3, 3)];
    envelope.message = valid;
    let encoded = replica_message(&envelope).expect("canonical notice");
    assert_eq!(parse_replica_message(&encoded.bytes).expect("decoded notice"), envelope);
    for message in refused {
        envelope.message = message;
        assert!(replica_message(&envelope).is_err(), "{:?}", envelope.message);
    }
}
