use super::super::*;

struct PortLabels<'a> {
    log: &'a str,
    snap: &'a str,
}

fn open_admission_port(root: &std::path::Path, labels: PortLabels<'_>) -> RedbReplicaPort {
    let adapter = crate::fabric_durability::RedbDurableStateAdapter::open(
        root,
        crate::fabric_durability::tests::profile(crate::fabric_durability::DurableAdapterKind::LiveRedb),
        crate::fabric_durability::tests::descriptor(),
    )
    .expect("Redb adapter");
    RedbReplicaPort::new(adapter, ReplicaStorageRefs {
        durable_log_ref: super::super::tests::test_ref(labels.log),
        snapshot_store_ref: super::super::tests::test_ref(labels.snap),
    })
    .expect("durability port")
}

fn run_recovery_peer_exchange(
    group: &crate::fabric_consistency::Group,
    port: &mut RedbReplicaPort,
    initial: ReplicaState,
) -> ReplicaState {
    let queries = apply_replica_event(&initial, ReplicaEvent::ElectionTimeout {
        timer_ref: initial.active_election_timer_ref.clone(),
    })
    .expect("query both peers");
    let mut state = queries.next.clone();
    let mut peers = std::collections::BTreeMap::from([
        (
            super::super::tests::NODE_B.to_string(),
            super::super::tests::started_state(group, super::super::tests::NODE_B),
        ),
        (
            super::super::tests::NODE_C.to_string(),
            super::super::tests::started_state(group, super::super::tests::NODE_C),
        ),
    ]);
    let mut pending = queries
        .effects
        .iter()
        .filter_map(|effect| {
            if let ReplicaEffect::Send { envelope } = effect {
                Some(envelope.clone())
            } else {
                None
            }
        })
        .collect::<std::collections::VecDeque<_>>();
    for _ in 0..32 {
        let Some(envelope) = pending.pop_front() else { break };
        let transition = if envelope.to == super::super::tests::NODE_A {
            let received =
                apply_replica_event(&state, ReplicaEvent::Message { envelope }).expect("receive peer evidence");
            persist_recovery_effects(port, &received.effects);
            state = received.next.clone();
            received
        } else {
            let peer = peers.get_mut(&envelope.to).expect("known recovery peer");
            let report = apply_replica_event(peer, ReplicaEvent::Message { envelope }).expect("peer report");
            *peer = report.next.clone();
            report
        };
        pending.extend(transition.effects.into_iter().filter_map(|effect| {
            if let ReplicaEffect::Send { envelope } = effect {
                Some(envelope)
            } else {
                None
            }
        }));
    }
    debug_assert_eq!(peers.len(), 2);
    debug_assert!(!state.node_id.is_empty());
    state
}

// r[verify molten.consensus.repair_admission]
#[test]
pub(in super::super) fn peer_admission_durably_clears_the_recovery_marker_and_retains_the_self_vote() {
    let root = crate::test_support::process_workspace("live-raft-recovery-admission-restart").expect("workspace");
    let group = super::super::tests::active_group();
    let startup =
        || recovery_start_plan(&group, super::super::tests::started_state(&group, super::super::tests::NODE_A));
    let labels = PortLabels {
        log: "admission-restart-log",
        snap: "admission-restart-snapshots",
    };
    let mut port = open_admission_port(&root, PortLabels {
        log: labels.log,
        snap: labels.snap,
    });
    port.persist_hard_state(TERM, None, HardStateRecovery::Required).expect("durable recovery marker");
    let recovery = port.plan_recovery(startup()).expect("recover marked empty log");
    persist_recovery_effects(&mut port, &recovery.start_plan.initial_effects);
    let state = run_recovery_peer_exchange(&group, &mut port, recovery.start_plan.state);
    assert!(matches!(state.rejoin, ReplicaRejoin::VoteFenced { through_term } if through_term == state.current_term));
    assert!(state.current_term > TERM, "admission must cross the durable higher-term barrier");
    assert_eq!(state.voted_for.as_deref(), Some(super::super::tests::NODE_A));
    drop(port);
    let port = open_admission_port(&root, labels);
    let reopened = port.plan_recovery(startup()).expect("admitted restart").start_plan.state;
    assert_eq!(reopened.rejoin, ReplicaRejoin::Voter);
    assert_eq!(reopened.current_term, state.current_term);
    assert_eq!(reopened.voted_for.as_deref(), Some(super::super::tests::NODE_A));
}

// r[verify molten.consensus.storage_fault_recovery]
#[test]
pub(in super::super) fn legacy_hard_state_history_remains_readable_before_v2_recovery_markers() {
    let root = crate::test_support::process_workspace("live-raft-legacy-hard-state").expect("workspace");
    let mut adapter = crate::fabric_durability::RedbDurableStateAdapter::open(
        &root,
        crate::fabric_durability::tests::profile(crate::fabric_durability::DurableAdapterKind::LiveRedb),
        crate::fabric_durability::tests::descriptor(),
    )
    .expect("Redb adapter");
    let value = crate::codec::canonical_bytes(&crate::codec::record("raft-hard-state-v1", vec![
        crate::codec::u64_value(TERM),
        crate::codec::record("some", vec![crate::codec::string(super::super::tests::NODE_B)]),
    ]))
    .expect("legacy encoding");
    let descriptor = adapter.state().descriptor.clone();
    let request = crate::fabric_durability::AppendRequest {
        adapter_id: descriptor.adapter_id,
        namespace_id: descriptor.namespace_id,
        generation: descriptor.generation,
        expected_sequence: adapter.state().next_log_sequence().expect("legacy sequence"),
        value_ref: crate::codec::content_ref_from_bytes(&value),
        value,
        durability: crate::fabric_durability::DurabilityLevel::MachineLoss,
    };
    adapter.append(&request).expect("legacy durable history");
    let mut port = RedbReplicaPort::new(adapter, ReplicaStorageRefs {
        durable_log_ref: super::super::tests::test_ref("legacy-hard-state-log"),
        snapshot_store_ref: super::super::tests::test_ref("legacy-hard-state-snapshots"),
    })
    .expect("durability port");
    let group = super::super::tests::active_group();
    let startup =
        || recovery_start_plan(&group, super::super::tests::started_state(&group, super::super::tests::NODE_A));
    let legacy = port.plan_recovery(startup()).expect("legacy replay").start_plan.state;
    assert_eq!(legacy.rejoin, ReplicaRejoin::Voter);
    assert_eq!(legacy.current_term, TERM);
    assert_eq!(legacy.voted_for.as_deref(), Some(super::super::tests::NODE_B));
    port.persist_hard_state(TERM, Some(super::super::tests::NODE_B), HardStateRecovery::Required)
        .expect("v2 durable marker");
    let marked = port.plan_recovery(startup()).expect("mixed version history").start_plan.state;
    assert!(matches!(marked.rejoin, ReplicaRejoin::Recovering(_)));
    assert_eq!(marked.current_term, TERM);
    assert_eq!(marked.voted_for.as_deref(), Some(super::super::tests::NODE_B));
}

pub(in super::super) fn assert_clean_reopen_keeps_recovery_fence(
    root: &std::path::Path,
    disk: &crate::fabric_durability::tests::FaultDisk,
    leader: &ReplicaState,
) {
    let reopened = uncertainty_port(root, disk);
    assert!(!reopened.adapter().is_repair_observed(), "exercise the clean-open safety gap");
    let group = super::super::tests::active_group();
    let recovery = reopened
        .plan_recovery(recovery_start_plan(
            &group,
            super::super::tests::started_state(&group, super::super::tests::NODE_A),
        ))
        .expect("recovery from durable intent");
    let state = recovery.start_plan.state;
    assert_eq!(state.current_term, leader.current_term);
    assert_eq!(state.voted_for, leader.voted_for);
    assert!(matches!(state.rejoin, ReplicaRejoin::Recovering(_)));
    let timeout = apply_replica_event(&state, ReplicaEvent::ElectionTimeout {
        timer_ref: state.active_election_timer_ref.clone(),
    })
    .expect("recovering node queries peers instead of campaigning");
    assert_eq!(timeout.next.role, ReplicaRole::Follower);
    assert!(!timeout.effects.iter().any(|effect| matches!(effect, ReplicaEffect::Send {
        envelope: ReplicaMessageEnvelope {
            message: Message::RequestVote { .. },
            ..
        }
    })));
    let denied = apply_replica_event(&state, ReplicaEvent::Message {
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: state.profile.group_binding_ref.clone(),
            service_generation: state.profile.service_generation,
            from: super::super::tests::NODE_B.to_string(),
            to: state.node_id.clone(),
            message: Message::RequestVote {
                term: state.current_term + 1,
                candidate_id: super::super::tests::NODE_B.to_string(),
                last_log_index: state.log.last().map_or(0, |entry| entry.index),
                last_log_term: state.log.last().map_or(0, |entry| entry.term),
                config_epoch: state.membership.config_epoch,
                fencing_epoch: state.profile.fencing_epoch,
            },
        },
    })
    .expect("higher-term vote request while recovering");
    assert!(matches!(
        super::super::tests::sent_envelope_to(&denied, super::super::tests::NODE_B).message,
        Message::VoteResponse { granted: false, .. }
    ));
}
