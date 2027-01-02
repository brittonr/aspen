//! Deterministic snapshot-boundary + retained-log-suffix membership reconstruction tests.

use super::*;

fn assert_live_snapshot_preserves_retained_suffix() {
    // Live CreateSnapshot while an uncommitted config sits in the retained suffix preserves suffix!
    let (leader, followers) = elect_dynamic_uncommitted(&[NODE_A, NODE_B, NODE_C], NODE_A);
    let (leader, followers) = commit_dynamic_noop(leader, followers);
    // Propose & commit AddLearner(node-d) at index 2 (epoch 2).
    let (leader, _followers) = propose_and_commit_config(
        leader,
        followers,
        ConfigLabels {
            request: "snap-add-d",
            config: "snap-live-cfg-2",
        },
        crate::reconfig::ConfigChange::AddLearner(NODE_D.into()),
    );
    assert_eq!(leader.commit_index, 2);
    assert_eq!(leader.membership.config_epoch, 2);

    // Append uncommitted AddLearner(node-e) at index 3 (epoch 3), then snapshot at last_applied = 2!
    let pending_e = apply_replica_event(&leader, ReplicaEvent::ProposeConfigChange {
        request_ref: test_ref("snap-add-e"),
        change: crate::reconfig::ConfigChange::AddLearner(NODE_E.into()),
        config_ref: test_ref("snap-live-cfg-3"),
    })
    .expect("uncommitted add-e")
    .next;
    assert_eq!(pending_e.last_applied, 2);
    assert_eq!(pending_e.membership.config_epoch, 3);

    let snap_step = apply_replica_event(&pending_e, ReplicaEvent::CreateSnapshot {
        application_state_ref: test_ref("app-state-2"),
    })
    .expect("create snapshot at index 2 with suffix config at index 3");
    let snap = snap_step.next.snapshot.as_ref().expect("snapshot created");
    assert_eq!(snap.last_included_index, 2);
    assert_eq!(snap.config_epoch, 2, "snapshot boundary must reflect config at last_applied=2");
    assert_eq!(snap.membership_ref, test_ref("snap-live-cfg-2"));
    // Effective membership MUST still be epoch 3 (snapshot boundary + retained suffix entry 3)!
    assert_eq!(snap_step.next.membership.config_epoch, 3);
    assert!(snap_step.next.learners.contains_key(NODE_E));
}

fn assert_follower_suffix_retention(
    cfg1: crate::reconfig::MembershipConfig,
    cfg2: &crate::reconfig::MembershipConfig,
    cfg3: &crate::reconfig::MembershipConfig,
    boundary: crate::reconfig::SnapshotConfigBoundary,
) {
    // Follower InstallSnapshot with matching boundary retains suffix config; non-matching discards it.
    let mut follower_mem = crate::reconfig::DynamicMembershipState::from_config(cfg1, 3).expect("follower dyn");
    follower_mem
        .append_replicated_config(
            crate::reconfig::ConfigLogEntry {
                log_index: 4,
                term: 2,
                change: crate::reconfig::ConfigChange::AddLearner(NODE_D.into()),
                config: cfg2.clone(),
            },
            4,
        )
        .expect("follower cfg2");
    follower_mem
        .append_replicated_config(
            crate::reconfig::ConfigLogEntry {
                log_index: 7,
                term: 2,
                change: crate::reconfig::ConfigChange::PromoteVoter(NODE_D.into()),
                config: cfg3.clone(),
            },
            5,
        )
        .expect("follower cfg3");
    follower_mem
        .install_snapshot(boundary.clone(), 5, crate::reconfig::SnapshotSuffixPolicy::RetainSuffix)
        .expect("retain suffix on matching snapshot");
    assert_eq!(follower_mem.active_config(), cfg3, "retained suffix config MUST survive snapshot install");
    assert_eq!(follower_mem.committed_config(), cfg2);

    follower_mem
        .install_snapshot(boundary, 4, crate::reconfig::SnapshotSuffixPolicy::DropSuffix)
        .expect("drop conflicting suffix");
    assert_eq!(follower_mem.active_config(), cfg2, "non-matching snapshot drops conflicting suffix");
}

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn snapshot_boundary_plus_retained_suffix_reconstructs_effective_membership_deterministically() {
    let cfg1 = dynamic_config(1, "snap-cfg-1", &[NODE_A, NODE_B, NODE_C], &[]);
    let cfg2 = dynamic_config(2, "snap-cfg-2", &[NODE_A, NODE_B, NODE_C], &[NODE_D]);
    let cfg3 = dynamic_config(3, "snap-cfg-3", &[NODE_A, NODE_B, NODE_C, NODE_D], &[]);

    let boundary = crate::reconfig::SnapshotConfigBoundary {
        last_included_index: 4,
        last_included_term: 2,
        config: cfg2.clone(),
    };
    let suffix = vec![crate::reconfig::ConfigLogEntry {
        log_index: 7,
        term: 2,
        change: crate::reconfig::ConfigChange::PromoteVoter(NODE_D.into()),
        config: cfg3.clone(),
    }];

    // Reconstruct when suffix entry 7 is uncommitted (commit_index = 5): committed = cfg2, active =
    // cfg3.
    let rec_uncommitted = crate::reconfig::reconstruct_from_snapshot_and_suffix(&boundary, &suffix, 5, 3)
        .expect("reconstruct uncommitted");
    assert_eq!(rec_uncommitted.committed_config, cfg2);
    assert_eq!(rec_uncommitted.active_config, cfg3);
    assert!(rec_uncommitted.pending.is_some());

    // Reconstruct when suffix entry 7 is committed (commit_index = 7): both committed & active = cfg3.
    let rec_committed =
        crate::reconfig::reconstruct_from_snapshot_and_suffix(&boundary, &suffix, 7, 3).expect("reconstruct committed");
    assert_eq!(rec_committed.committed_config, cfg3);
    assert_eq!(rec_committed.active_config, cfg3);
    assert!(rec_committed.pending.is_none());

    assert_live_snapshot_preserves_retained_suffix();
    assert_follower_suffix_retention(cfg1, &cfg2, &cfg3, boundary);
}
