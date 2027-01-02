//! Verification tests for `recover-single-member-disk-loss` re-entry across `live-raft-dynamic-v1`
//! reconfiguration: nonempty no-vote fence strictly at `max(own_term, max_reported_term) + 1`,
//! follow-only-leader `>= fence_term`, commit covering entry `>= fence_term`, floor-phase resume
//! on restart before admission, proven quorum removal for `C_auth`, and fail-closed denial of
//! unproven subset floors.

mod reentry;

use super::*;

#[derive(Clone, Copy)]
pub(super) struct RecoveryReportInput<'a> {
    pub(super) from: &'a str,
    pub(super) to: &'a str,
    pub(super) round_ref: &'a str,
    pub(super) term: u64,
    pub(super) last_log_index: u64,
    pub(super) commit_index: u64,
    pub(super) config_epoch: u64,
}

pub(super) fn recovery_report(input: RecoveryReportInput<'_>) -> ReplicaMessageEnvelope {
    let RecoveryReportInput {
        from,
        to,
        round_ref,
        term,
        last_log_index,
        commit_index,
        config_epoch,
    } = input;
    ReplicaMessageEnvelope {
        group_binding_ref: profile().group_binding_ref,
        service_generation: 1,
        from: from.to_owned(),
        to: to.to_owned(),
        message: Message::RecoveryReport {
            term,
            peer_id: from.to_owned(),
            round_ref: round_ref.to_owned(),
            observation_ref: test_ref(&format!("obs-{from}-{term}-{last_log_index}")),
            from_index: u64::MAX,
            last_log_index,
            commit_index,
            entries: Vec::new(),
            snapshot: None,
            config_epoch,
            fencing_epoch: 1,
        },
    }
}

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn dynamic_disk_loss_denies_unproven_subset_floor_and_reenters_after_proven_removal_and_fence_commit() {
    let c_auth_4 = dynamic_config(1, "rebuild-c-auth-4", &[NODE_A, NODE_B, NODE_C, NODE_D], &[]);
    let c_auth_3 = dynamic_config(2, "rebuild-c-auth-3", &[NODE_B, NODE_C, NODE_D], &[]);
    let round = test_ref("rebuild-round-d");
    let node_d = crate::transition::begin_rebuild(
        &dynamic_node(NODE_D, c_auth_4),
        RebuildCause::EmptyStart,
        round.clone(),
        &TestIdentity,
    )
    .expect("node-d rebuild");

    // Nonempty reports from only {node-b, node-c} (subset of C_auth_4 missing node-a) keep Floor!
    let step_b = apply_replica_event(&node_d, ReplicaEvent::Message {
        envelope: recovery_report(RecoveryReportInput {
            from: NODE_B,
            to: NODE_D,
            round_ref: &round,
            term: 4,
            last_log_index: 10,
            commit_index: 10,
            config_epoch: 2,
        }),
    })
    .expect("report b");
    let step_c = apply_replica_event(&step_b.next, ReplicaEvent::Message {
        envelope: recovery_report(RecoveryReportInput {
            from: NODE_C,
            to: NODE_D,
            round_ref: &round,
            term: 5,
            last_log_index: 10,
            commit_index: 10,
            config_epoch: 2,
        }),
    })
    .expect("report c");
    assert!(matches!(
        step_c.next.rejoin,
        ReplicaRejoin::Rebuilding(Rebuild {
            phase: RebuildPhase::Floor { .. },
            ..
        })
    ));

    // Unproven subset removal proof and tampered snapshot boundary MUST deny fail-closed!
    let removal_entry = crate::reconfig::ConfigLogEntry {
        log_index: 9,
        term: 4,
        change: crate::reconfig::ConfigChange::RemoveVoter(NODE_A.into()),
        config: c_auth_3.clone(),
    };
    reentry::assert_unproven_removal_proofs_denied(&step_c.next, &c_auth_3, &removal_entry);

    // Valid quorum proof (3 distinct voters of C_auth_4 attesting committed removal of node-a)
    // advances C_auth to {node-b, node-c, node-d} and immediately completes the floor -> Fenced at
    // fence_term = max(own=5, reported=5) + 1 = 6 (strictly one above!).
    let valid_proof = crate::reconfig::CommittedRemovalProof::QuorumReports {
        removed_voter: NODE_A.into(),
        removal_entry: Box::new(removal_entry),
        attestations: vec![
            crate::reconfig::CommittedRemovalAttestation {
                voter_id: NODE_A.into(),
                commit_index: 9,
                reported_term: 4,
            },
            crate::reconfig::CommittedRemovalAttestation {
                voter_id: NODE_B.into(),
                commit_index: 10,
                reported_term: 4,
            },
            crate::reconfig::CommittedRemovalAttestation {
                voter_id: NODE_C.into(),
                commit_index: 10,
                reported_term: 5,
            },
        ],
    };
    let fenced_step = apply_replica_event(&step_c.next, ReplicaEvent::AdvanceRebuildConfig {
        proof: Box::new(valid_proof),
    })
    .expect("proven committed removal advances C_auth and fences");
    let fenced_at_7 = reentry::assert_fenced_term_six_and_restart_to_seven(&fenced_step);
    reentry::assert_admission_requires_commit_at_fence_term(&fenced_at_7);
}
