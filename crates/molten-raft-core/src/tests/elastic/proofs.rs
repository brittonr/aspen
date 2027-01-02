//! Verification tests for `live-raft-dynamic-v1` all-empty bootstrap disk-loss branch and
//! verified `SnapshotBoundary` committed-removal proof.

use super::*;

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn dynamic_disk_loss_all_empty_bootstrap_preserves_zero_or_moves_above_reported_term() {
    let cfg = dynamic_config(1, "boot-cfg-1", &[NODE_A, NODE_B, NODE_C], &[]);
    let round = test_ref("boot-round-a");
    let rebuilding = crate::transition::begin_rebuild(
        &dynamic_node(NODE_A, cfg.clone()),
        RebuildCause::EmptyStart,
        round.clone(),
        &TestIdentity,
    )
    .expect("enter rebuild");

    // Branch 1: all reports empty at term 0 -> admit immediately keeping INITIAL_TERM (0).
    let after_b = apply_replica_event(&rebuilding, ReplicaEvent::Message {
        envelope: super::diskloss::recovery_report(super::diskloss::RecoveryReportInput {
            from: NODE_B,
            to: NODE_A,
            round_ref: &round,
            term: 0,
            last_log_index: 0,
            commit_index: 0,
            config_epoch: 1,
        }),
    })
    .expect("report b");
    assert!(matches!(after_b.next.rejoin, ReplicaRejoin::Rebuilding(_)));

    let after_c = apply_replica_event(&after_b.next, ReplicaEvent::Message {
        envelope: super::diskloss::recovery_report(super::diskloss::RecoveryReportInput {
            from: NODE_C,
            to: NODE_A,
            round_ref: &round,
            term: 0,
            last_log_index: 0,
            commit_index: 0,
            config_epoch: 1,
        }),
    })
    .expect("report c");
    assert_eq!(after_c.next.rejoin, ReplicaRejoin::Voter);
    assert_eq!(after_c.next.current_term, INITIAL_TERM);
    assert!(after_c.effects.contains(&ReplicaEffect::PersistRebuildMarker { rebuild: None }));
    assert!(!after_c.effects.iter().any(|e| matches!(e, ReplicaEffect::PersistHardState { .. })));

    // Branch 2: all reports empty, but peer C already reached term 3 -> durably move with NO vote
    // to max(own_term=0, reported=3) + 1 = 4 before clearing rebuild marker.
    let round2 = test_ref("boot-round-a-2");
    let rebuilding2 = crate::transition::begin_rebuild(
        &dynamic_node(NODE_A, cfg),
        RebuildCause::EmptyStart,
        round2.clone(),
        &TestIdentity,
    )
    .expect("enter rebuild 2");
    let s1 = apply_replica_event(&rebuilding2, ReplicaEvent::Message {
        envelope: super::diskloss::recovery_report(super::diskloss::RecoveryReportInput {
            from: NODE_B,
            to: NODE_A,
            round_ref: &round2,
            term: 0,
            last_log_index: 0,
            commit_index: 0,
            config_epoch: 1,
        }),
    })
    .expect("report b2");
    let s2 = apply_replica_event(&s1.next, ReplicaEvent::Message {
        envelope: super::diskloss::recovery_report(super::diskloss::RecoveryReportInput {
            from: NODE_C,
            to: NODE_A,
            round_ref: &round2,
            term: 3,
            last_log_index: 0,
            commit_index: 0,
            config_epoch: 1,
        }),
    })
    .expect("report c2");
    assert_eq!(s2.next.rejoin, ReplicaRejoin::Voter);
    assert_eq!(s2.next.current_term, 4);
    assert_eq!(s2.next.voted_for, None);
    let hard_pos = s2.effects.iter().position(|e| {
        matches!(e, ReplicaEffect::PersistHardState {
            term: 4,
            voted_for: None,
            is_recovery_required: false,
        })
    });
    let clear_pos = s2.effects.iter().position(|e| *e == ReplicaEffect::PersistRebuildMarker { rebuild: None });
    assert!(hard_pos.zip(clear_pos).is_some_and(|(h, c)| h < c));
}

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn dynamic_disk_loss_accepts_verified_snapshot_boundary_proof_for_committed_removal() {
    let c_auth_4 = dynamic_config(1, "snap-c-auth-4", &[NODE_A, NODE_B, NODE_C, NODE_D], &[]);
    let c_auth_3 = dynamic_config(2, "snap-c-auth-3", &[NODE_B, NODE_C, NODE_D], &[]);
    let round = test_ref("snap-proof-round-d");
    let node_d = crate::transition::begin_rebuild(
        &dynamic_node(NODE_D, c_auth_4),
        RebuildCause::EmptyStart,
        round.clone(),
        &TestIdentity,
    )
    .expect("node-d rebuild");

    let s1 = apply_replica_event(&node_d, ReplicaEvent::Message {
        envelope: super::diskloss::recovery_report(super::diskloss::RecoveryReportInput {
            from: NODE_B,
            to: NODE_D,
            round_ref: &round,
            term: 3,
            last_log_index: 12,
            commit_index: 12,
            config_epoch: 2,
        }),
    })
    .expect("report b");
    let s2 = apply_replica_event(&s1.next, ReplicaEvent::Message {
        envelope: super::diskloss::recovery_report(super::diskloss::RecoveryReportInput {
            from: NODE_C,
            to: NODE_D,
            round_ref: &round,
            term: 3,
            last_log_index: 12,
            commit_index: 12,
            config_epoch: 2,
        }),
    })
    .expect("report c");

    let mut verified_snap = ReplicaSnapshot {
        snapshot_ref: String::new(),
        group_binding_ref: profile().group_binding_ref,
        membership_ref: c_auth_3.config_ref.clone(),
        config_epoch: 2,
        fencing_epoch: 1,
        last_included_index: 12,
        last_included_term: 3,
        application_state_ref: test_ref("app-12"),
        completed_requests: std::collections::BTreeMap::new(),
    };
    verified_snap.snapshot_ref = snapshot_ref(&verified_snap).expect("canonical snapshot ref");

    let proof = crate::reconfig::CommittedRemovalProof::SnapshotBoundary {
        removed_voter: NODE_A.into(),
        reporter_id: NODE_B.into(),
        snapshot: Box::new(verified_snap),
        boundary: Box::new(crate::reconfig::SnapshotConfigBoundary {
            last_included_index: 12,
            last_included_term: 3,
            config: c_auth_3,
        }),
    };
    let advanced = apply_replica_event(&s2.next, ReplicaEvent::AdvanceRebuildConfig { proof: Box::new(proof) })
        .expect("verified snapshot boundary advances C_auth and fences");
    let fence = match &advanced.next.rejoin {
        ReplicaRejoin::Rebuilding(r) => r.fence_term().expect("fenced"),
        other => panic!("expected Fenced(4), got {other:?}"),
    };
    assert_eq!(fence, 4);
    assert_eq!(advanced.next.current_term, 4);
    assert_eq!(advanced.next.voted_for, None);
}
