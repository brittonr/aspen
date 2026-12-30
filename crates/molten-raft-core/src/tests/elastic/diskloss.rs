//! Verification tests for `recover-single-member-disk-loss` re-entry across `live-raft-dynamic-v1`
//! reconfiguration: nonempty no-vote fence strictly at `max(own_term, max_reported_term) + 1`,
//! follow-only-leader `>= fence_term`, commit covering entry `>= fence_term`, floor-phase resume
//! on restart before admission, proven quorum removal for `C_auth`, and fail-closed denial of
//! unproven subset floors.

use super::*;

pub(super) fn recovery_report(
    from: &str,
    to: &str,
    round_ref: &str,
    term: u64,
    last_log_index: u64,
    commit_index: u64,
    config_epoch: u64,
) -> ReplicaMessageEnvelope {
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
        envelope: recovery_report(NODE_B, NODE_D, &round, 4, 10, 10, 2),
    })
    .expect("report b");
    let step_c = apply_replica_event(&step_b.next, ReplicaEvent::Message {
        envelope: recovery_report(NODE_C, NODE_D, &round, 5, 10, 10, 2),
    })
    .expect("report c");
    assert!(matches!(
        step_c.next.rejoin,
        ReplicaRejoin::Rebuilding(Rebuild {
            phase: RebuildPhase::Floor { .. },
            ..
        })
    ));

    // Unproven subset removal proof (only 2 attestations < quorum(4) = 3) MUST deny fail-closed!
    let removal_entry = crate::reconfig::ConfigLogEntry {
        log_index: 9,
        term: 4,
        change: crate::reconfig::ConfigChange::RemoveVoter(NODE_A.into()),
        config: c_auth_3.clone(),
    };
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
    let subset_err = apply_replica_event(&step_c.next, ReplicaEvent::AdvanceRebuildConfig {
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
            config: c_auth_3,
        }),
    };
    assert!(
        apply_replica_event(&step_c.next, ReplicaEvent::AdvanceRebuildConfig {
            proof: Box::new(tampered_proof),
        })
        .is_err()
    );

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
    let r1 = apply_replica_event(&resumed, ReplicaEvent::Message {
        envelope: recovery_report(NODE_B, NODE_D, &restart_round, 6, 10, 10, 2),
    })
    .expect("post-restart report b");
    let r2 = apply_replica_event(&r1.next, ReplicaEvent::Message {
        envelope: recovery_report(NODE_C, NODE_D, &restart_round, 6, 10, 10, 2),
    })
    .expect("post-restart report c");
    let new_fence = match &r2.next.rejoin {
        ReplicaRejoin::Rebuilding(r) => r.fence_term().expect("re-fenced at 7"),
        other => panic!("expected Fenced(7), got {other:?}"),
    };
    assert_eq!(new_fence, 7);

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
    let follow_pre = apply_replica_event(&r2.next, ReplicaEvent::Message {
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: r2.next.profile.group_binding_ref.clone(),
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
