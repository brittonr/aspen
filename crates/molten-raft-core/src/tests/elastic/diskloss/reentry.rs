//! Verification helpers for dynamic disk-loss rebuild proof rejection, restart fencing, and
//! admission.

use super::*;

pub(super) fn assert_unproven_removal_proofs_denied(
    state: &ReplicaState,
    c_auth_3: &crate::reconfig::MembershipConfig,
    removal_entry: &crate::reconfig::ConfigLogEntry,
) {
    // Unproven subset removal proof (only 2 attestations < quorum(4) = 3) MUST deny fail-closed!
    let subset_proof = crate::reconfig::CommittedRemovalProof::QuorumReports {
        removed_voter: NODE_A.into(),
        removal_entry: Box::new(removal_entry.clone()),
        attestations: vec![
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
    let subset_err = apply_replica_event(state, ReplicaEvent::AdvanceRebuildConfig {
        proof: Box::new(subset_proof),
    })
    .expect_err("unproven subset removal proof must deny");
    assert!(subset_err.to_string().contains("without proven committed removal"), "{subset_err}");

    // Unverified tampered snapshot boundary MUST also deny fail-closed!
    let tampered_snapshot = ReplicaSnapshot {
        snapshot_ref: test_ref("forged-snapshot-ref"),
        group_binding_ref: profile().group_binding_ref,
        membership_ref: c_auth_3.config_ref.clone(),
        config_epoch: 2,
        fencing_epoch: 1,
        last_included_index: 10,
        last_included_term: 4,
        application_state_ref: test_ref("app-10"),
        completed_requests: std::collections::BTreeMap::new(),
    };
    let tampered_proof = crate::reconfig::CommittedRemovalProof::SnapshotBoundary {
        removed_voter: NODE_A.into(),
        reporter_id: NODE_B.into(),
        snapshot: Box::new(tampered_snapshot),
        boundary: Box::new(crate::reconfig::SnapshotConfigBoundary {
            last_included_index: 10,
            last_included_term: 4,
            config: c_auth_3.clone(),
        }),
    };
    assert!(
        apply_replica_event(state, ReplicaEvent::AdvanceRebuildConfig {
            proof: Box::new(tampered_proof),
        })
        .is_err()
    );
}

pub(super) fn assert_fenced_term_six_and_restart_to_seven(fenced_step: &ReplicaTransition) -> ReplicaState {
    let fence_term = match &fenced_step.next.rejoin {
        ReplicaRejoin::Rebuilding(r) => r.fence_term().expect("fenced"),
        other => panic!("expected Fenced rebuild, got {other:?}"),
    };
    assert_eq!(fence_term, 6, "fence_term MUST be strictly max(own_term, max_reported_term) + 1");
    assert_eq!(fenced_step.next.current_term, 6);
    assert_eq!(fenced_step.next.voted_for, None);
    assert!(fenced_step.effects.iter().any(|e| matches!(e, ReplicaEffect::PersistHardState {
        term: 6,
        voted_for: None,
        is_recovery_required: false,
    })));

    // Fenced member refuses votes AND ignores leaders below fence_term (term 5).
    let old_leader_append = ReplicaMessageEnvelope {
        group_binding_ref: fenced_step.next.profile.group_binding_ref.clone(),
        service_generation: 1,
        from: NODE_B.into(),
        to: NODE_D.into(),
        message: Message::AppendEntries {
            term: 5,
            leader_id: NODE_B.into(),
            prev_log_index: 0,
            prev_log_term: 0,
            entries: Vec::new(),
            leader_commit: 0,
            config_epoch: 2,
            fencing_epoch: 1,
        },
    };
    let ignored_old = apply_replica_event(&fenced_step.next, ReplicaEvent::Message {
        envelope: old_leader_append,
    })
    .expect("old leader rejected");
    assert_eq!(ignored_old.next.leader_id, None);
    assert!(matches!(ignored_old.next.rejoin, ReplicaRejoin::Rebuilding(_)));

    // Restart before admission MUST resume from Floor phase keeping durable term 6, so next fence
    // is max(own=6, reported=6) + 1 = 7!
    let restart_round = test_ref("rebuild-round-d-restarted");
    let resumed = crate::transition::begin_rebuild(
        &fenced_step.next,
        RebuildCause::EmptyStart,
        restart_round.clone(),
        &TestIdentity,
    )
    .expect("restart resumes rebuild in Floor phase");
    assert_eq!(resumed.current_term, 6);
    assert!(matches!(
        resumed.rejoin,
        ReplicaRejoin::Rebuilding(Rebuild {
            phase: RebuildPhase::Floor { .. },
            ..
        })
    ));
    let r1 = apply_replica_event(&resumed, report_d_term_six(NODE_B, RoundRef(&restart_round)))
        .expect("post-restart report b");
    let r2 = apply_replica_event(&r1.next, report_d_term_six(NODE_C, RoundRef(&restart_round)))
        .expect("post-restart report c");
    let new_fence = match &r2.next.rejoin {
        ReplicaRejoin::Rebuilding(r) => r.fence_term().expect("re-fenced at 7"),
        other => panic!("expected Fenced(7), got {other:?}"),
    };
    assert_eq!(new_fence, 7);
    r2.next
}

#[derive(Clone, Copy)]
struct RoundRef<'a>(&'a str);

fn report_d_term_six(from: &str, round_ref: RoundRef<'_>) -> ReplicaEvent {
    ReplicaEvent::Message {
        envelope: recovery_report(RecoveryReportInput {
            from,
            to: NODE_D,
            round_ref: round_ref.0,
            term: 6,
            last_log_index: 10,
            commit_index: 10,
            config_epoch: 2,
        }),
    }
}

pub(super) fn assert_admission_requires_commit_at_fence_term(fenced_at_7: &ReplicaState) {
    // Entry committed at term 6 (< fence 7) does NOT admit; entry committed at term 7 (>= fence 7)
    // ADMITS!
    let pre_fence_entry = ReplicatedEntry {
        index: 1,
        term: 6,
        request_ref: test_ref("pre-fence-req"),
        command_ref: test_ref("pre-fence-cmd"),
        command_schema_ref: test_ref("pre-fence-schema"),
    };
    let at_fence_entry = ReplicatedEntry {
        index: 2,
        term: 7,
        request_ref: test_ref("at-fence-req"),
        command_ref: test_ref("at-fence-cmd"),
        command_schema_ref: test_ref("at-fence-schema"),
    };
    let follow_pre = apply_replica_event(fenced_at_7, ReplicaEvent::Message {
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: fenced_at_7.profile.group_binding_ref.clone(),
            service_generation: 1,
            from: NODE_B.into(),
            to: NODE_D.into(),
            message: Message::AppendEntries {
                term: 7,
                leader_id: NODE_B.into(),
                prev_log_index: 0,
                prev_log_term: 0,
                entries: vec![pre_fence_entry],
                leader_commit: 1,
                config_epoch: 2,
                fencing_epoch: 1,
            },
        },
    })
    .expect("commit below fence term");
    assert!(
        matches!(follow_pre.next.rejoin, ReplicaRejoin::Rebuilding(_)),
        "commit covering only term 6 < fence 7 MUST NOT admit"
    );

    let follow_fence = apply_replica_event(&follow_pre.next, ReplicaEvent::Message {
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: follow_pre.next.profile.group_binding_ref.clone(),
            service_generation: 1,
            from: NODE_B.into(),
            to: NODE_D.into(),
            message: Message::AppendEntries {
                term: 7,
                leader_id: NODE_B.into(),
                prev_log_index: 1,
                prev_log_term: 6,
                entries: vec![at_fence_entry],
                leader_commit: 2,
                config_epoch: 2,
                fencing_epoch: 1,
            },
        },
    })
    .expect("commit at fence term admits");
    assert_eq!(follow_fence.next.rejoin, ReplicaRejoin::Voter, "commit covering term >= 7 admits voter");
    assert!(follow_fence.effects.contains(&ReplicaEffect::PersistRebuildMarker { rebuild: None }));
}
