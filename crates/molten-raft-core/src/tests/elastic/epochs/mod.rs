//! Verification tests for config-bound quorum rounds cancelling on append/truncation/snapshot
//! (zero stale quorum credit) and deterministic snapshot-boundary + retained-log-suffix membership
//! reconstruction.

mod snap;

use super::*;

fn assert_truncate_and_snapshot_cancel_rounds(
    dyn_state: &mut crate::reconfig::DynamicMembershipState,
    cfg1: &crate::reconfig::MembershipConfig,
) {
    // Open a new AppendCommit round bound to cfg2, then truncate index 5 back to cfg1.
    assert!(
        dyn_state
            .rounds_mut()
            .open_round(crate::reconfig::QuorumRoundKind::AppendCommit, "r-2".into(), 2, [NODE_A.to_owned()])
    );
    let active_cfg2 = dyn_state.active_config().clone();
    // Stale grant from epoch 1 MUST add zero credit even while cfg2 is active.
    assert!(!dyn_state.rounds_mut().record_grant(
        &crate::reconfig::QuorumGrant {
            kind: crate::reconfig::QuorumRoundKind::AppendCommit,
            round_id: "r-2",
            voter_id: NODE_B,
            term: 2,
            config_epoch: 1,
            config_ref: &cfg1.config_ref,
        },
        &active_cfg2,
    ));

    // Truncating back to index 4 cancels r-2 and restores cfg1; prior cfg2 ACKs get zero credit!
    let cancelled_on_truncate = dyn_state
        .truncate_suffix(crate::reconfig::TruncateSuffixBounds {
            truncated_to_index: 4,
            commit_index: 4,
        })
        .expect("truncate cfg2");
    assert_eq!(cancelled_on_truncate.len(), 1);
    assert_eq!(dyn_state.config_epoch(), 1);
    assert_eq!(dyn_state.config_ref(), cfg1.config_ref);
    let restored_cfg = dyn_state.active_config().clone();
    assert!(!dyn_state.rounds_mut().record_grant(
        &crate::reconfig::QuorumGrant {
            kind: crate::reconfig::QuorumRoundKind::AppendCommit,
            round_id: "r-2",
            voter_id: NODE_B,
            term: 2,
            config_epoch: 2,
            config_ref: &active_cfg2.config_ref,
        },
        &restored_cfg,
    ));

    // Snapshot install replacing config also cancels in-flight rounds.
    assert!(
        dyn_state
            .rounds_mut()
            .open_round(crate::reconfig::QuorumRoundKind::ReadProbe, "read-1".into(), 3, [NODE_A.to_owned()])
    );
    let snap_cfg = dynamic_config(3, "round-cfg-snap-3", &[NODE_A, NODE_B, NODE_C, NODE_D], &[]);
    let cancelled_on_snap = dyn_state
        .install_snapshot(
            crate::reconfig::SnapshotConfigBoundary {
                last_included_index: 10,
                last_included_term: 3,
                config: snap_cfg,
            },
            10,
            crate::reconfig::SnapshotSuffixPolicy::DropSuffix,
        )
        .expect("install snapshot");
    assert_eq!(cancelled_on_snap.len(), 1);
    assert_eq!(dyn_state.rounds().open_round_count(), 0);
}

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn config_bound_quorum_rounds_cancel_on_append_truncation_and_snapshot_discarding_stale_credit() {
    let cfg1 = dynamic_config(1, "round-cfg-1", &[NODE_A, NODE_B, NODE_C], &[]);
    let mut dyn_state = crate::reconfig::DynamicMembershipState::from_config(cfg1.clone(), 3).expect("init dyn");

    // Open all four quorum round classes bound to (epoch=1, cfg1).
    for kind in [
        crate::reconfig::QuorumRoundKind::PreVote,
        crate::reconfig::QuorumRoundKind::RequestVote,
        crate::reconfig::QuorumRoundKind::AppendCommit,
        crate::reconfig::QuorumRoundKind::ReadProbe,
    ] {
        assert!(dyn_state.rounds_mut().open_round(kind, "r-1".into(), 2, [NODE_A.to_owned()]));
    }
    assert_eq!(dyn_state.rounds().open_round_count(), 4);

    // Proposing a config entry cancels all 4 open rounds bound to cfg1.
    dyn_state
        .propose_with_barrier(crate::reconfig::ProposeConfigRequest {
            log_index: 5,
            term: 2,
            commit_index: 4,
            commit_term: 2,
            change: crate::reconfig::ConfigChange::AddLearner(NODE_D.into()),
            next_config_ref: test_ref("round-cfg-2"),
        })
        .expect("propose cfg2");
    assert_eq!(dyn_state.last_cancelled_rounds().len(), 4);
    assert_eq!(dyn_state.rounds().open_round_count(), 0);

    assert_truncate_and_snapshot_cancel_rounds(&mut dyn_state, &cfg1);
}

fn assert_follower_truncates_uncommitted_config(
    reconfig: &ReplicaTransition,
    follower: &ReplicaState,
    config_index: u64,
) {
    // Follower receiving conflicting AppendEntries that truncates an uncommitted config entry
    // rolls back to epoch 1 and cancels any open pre-vote round.
    let append_b = sent_envelope_to(reconfig, NODE_B);
    let cfg_entry = reconfig
        .next
        .dynamic_membership
        .as_ref()
        .expect("dyn")
        .config_log()
        .get(&config_index)
        .expect("cfg log")
        .clone();
    let follower_with_cfg = apply_replica_event(follower, ReplicaEvent::DynamicMessage {
        envelope: append_b,
        config_entries: vec![cfg_entry],
        snapshot_config: None,
    })
    .expect("follower appends uncommitted cfg")
    .next;
    assert_eq!(follower_with_cfg.membership.config_epoch, 2);

    // Conflicting term-2 AppendEntries replaces index `config_index` with a normal command -> truncates
    // cfg2!
    let replacement = ReplicatedEntry {
        index: config_index,
        term: 2,
        request_ref: test_ref("replacement-req"),
        command_ref: test_ref("replacement-cmd"),
        command_schema_ref: test_ref("replacement-schema"),
    };
    let truncate_env = ReplicaMessageEnvelope {
        group_binding_ref: follower_with_cfg.profile.group_binding_ref.clone(),
        service_generation: follower_with_cfg.profile.service_generation,
        from: NODE_C.into(),
        to: NODE_B.into(),
        message: Message::AppendEntries {
            term: 2,
            leader_id: NODE_C.into(),
            prev_log_index: config_index - 1,
            prev_log_term: 1,
            entries: vec![replacement],
            leader_commit: config_index - 1,
            config_epoch: 1,
            fencing_epoch: 1,
        },
    };
    let truncated = apply_replica_event(&follower_with_cfg, ReplicaEvent::Message { envelope: truncate_env })
        .expect("truncation rolls back uncommitted config");
    assert_eq!(truncated.next.membership.config_epoch, 1);
    assert!(truncated.next.learners.is_empty());
    assert!(truncated.next.pre_vote.is_none());
}

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn replica_discards_stale_config_read_and_append_credit_and_cancels_reads_on_reconfig() {
    let (leader, followers) = elect_dynamic_uncommitted(&[NODE_A, NODE_B, NODE_C], NODE_A);
    let (leader, followers) = commit_dynamic_noop(leader, followers);

    // Open a linearizable read bound to epoch 1.
    let read_req = test_ref("read-before-reconfig");
    let read_started = apply_replica_event(&leader, ReplicaEvent::Read {
        request_ref: read_req.clone(),
        mode: ReadMode::Linearizable,
    })
    .expect("start read");
    assert!(read_started.next.pending_reads.contains_key(&read_req));

    // Propose a config change (epoch 2): the in-flight read bound to epoch 1 MUST be cancelled.
    let reconfig = apply_replica_event(&read_started.next, ReplicaEvent::ProposeConfigChange {
        request_ref: test_ref("req-cancel-read"),
        change: crate::reconfig::ConfigChange::AddLearner(NODE_D.into()),
        config_ref: test_ref("cfg-epoch-2-cancel-read"),
    })
    .expect("reconfig cancels read");
    assert!(reconfig.next.pending_reads.is_empty());
    assert!(reconfig.effects.iter().any(|eff| matches!(
        eff,
        ReplicaEffect::ReadOutcome {
            request_ref,
            disposition: ReadDisposition::Retryable,
            ..
        } if request_ref == &read_req
    )));

    // Stale AppendResponse carrying config_epoch = 1 arriving at leader in config_epoch = 2
    // MUST be discarded with zero commit credit!
    let config_index = reconfig.next.log.last().expect("config entry").index;
    let stale_append_ack = ReplicaMessageEnvelope {
        group_binding_ref: reconfig.next.profile.group_binding_ref.clone(),
        service_generation: reconfig.next.profile.service_generation,
        from: NODE_B.into(),
        to: NODE_A.into(),
        message: Message::AppendResponse {
            term: reconfig.next.current_term,
            follower_id: NODE_B.into(),
            success: true,
            request_prev_log_index: config_index - 1,
            match_index: config_index,
            conflict_index: config_index + 1,
            config_epoch: 1,
            fencing_epoch: 1,
        },
    };
    let after_stale = apply_replica_event(&reconfig.next, ReplicaEvent::Message {
        envelope: stale_append_ack,
    })
    .expect("stale ack discarded cleanly");
    assert_eq!(
        after_stale.next.commit_index, reconfig.next.commit_index,
        "stale epoch-1 ack must not commit epoch-2"
    );
    assert!(after_stale.next.dynamic_membership.as_ref().expect("dyn").has_pending());

    assert_follower_truncates_uncommitted_config(&reconfig, &followers[0], config_index);
}
