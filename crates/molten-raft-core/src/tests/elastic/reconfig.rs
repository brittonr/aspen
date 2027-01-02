//! Verification tests for `live-raft-dynamic-v1` current-term commit barrier, single-server
//! `3 -> 4 -> 5 -> 4 -> 3` reconfiguration, overlapping-change denial, learner catch-up gating,
//! and removed-leader step-down on commit.

use super::*;

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn premature_reconfiguration_before_current_term_commit_denies_fail_closed() {
    let (leader, _followers) = elect_dynamic_uncommitted(&[NODE_A, NODE_B, NODE_C], NODE_A);
    // Election no-op is appended at index 1 in term 1, but commit_index is still 0.
    assert_eq!(leader.log.len(), 1);
    assert!(leader.log[0].is_leader_noop());
    assert_eq!(leader.commit_index, 0);
    assert!(!crate::transition::has_committed_in_current_term(&leader));

    // Appending the no-op alone MUST NOT satisfy the current-term commit barrier.
    let err = apply_replica_event(&leader, ReplicaEvent::ProposeConfigChange {
        request_ref: test_ref("premature-reconfig-req"),
        change: crate::reconfig::ConfigChange::AddLearner(NODE_D.into()),
        config_ref: test_ref("premature-cfg-2"),
    })
    .expect_err("premature reconfiguration before current-term commit must deny");
    assert!(err.to_string().contains("commit an entry in its current term"), "{err}");

    // Pure DynamicMembershipState::propose_with_barrier also denies when commit_term < term.
    let mut mem =
        crate::reconfig::DynamicMembershipState::new_ha([NODE_A.into(), NODE_B.into(), NODE_C.into()], [], [])
            .expect("ha membership");
    assert_eq!(
        mem.propose_with_barrier(crate::reconfig::ProposeConfigRequest {
            log_index: 2,
            term: 3,
            commit_index: 1,
            commit_term: 2,
            change: crate::reconfig::ConfigChange::AddLearner(NODE_D.into()),
            next_config_ref: test_ref("cfg-epoch-2"),
        }),
        Err(crate::reconfig::ReconfigError::CurrentTermCommitRequired {
            term: 3,
            commit_index: 1,
        })
    );
}

fn assert_scale_four_to_five_and_back_to_three(leader: ReplicaState, followers: Vec<ReplicaState>) {
    // 3. AddLearner(node-e) -> catch up -> PromoteVoter(node-e) -> 4 -> 5 voters (quorum 3), epoch 5.
    let (leader, mut followers) = propose_and_commit_config(
        leader,
        followers,
        ConfigLabels {
            request: "req-add-e",
            config: "cfg-4-add-e",
        },
        crate::reconfig::ConfigChange::AddLearner(NODE_E.into()),
    );
    let learner_e = dynamic_node(NODE_E, leader.dynamic_membership.as_ref().expect("dyn").active_config().clone());
    followers.push(learner_e);
    let catchup_e = apply_replica_event(&leader, ReplicaEvent::HeartbeatTimeout).expect("catchup e");
    let (leader, followers) = replicate_dynamic_step(&catchup_e, followers);
    let (leader, followers) = propose_and_commit_config(
        leader,
        followers,
        ConfigLabels {
            request: "req-promote-e",
            config: "cfg-5-promote-e",
        },
        crate::reconfig::ConfigChange::PromoteVoter(NODE_E.into()),
    );
    assert_eq!(leader.membership.voters.len(), 5);
    assert_eq!(leader.membership.config_epoch, 5);
    assert_eq!(leader.membership.membership_ref, test_ref("cfg-5-promote-e"));

    // 4. RemoveVoter(node-e) -> 5 -> 4 voters (distinct config_ref, epoch 6).
    let (leader, followers) = propose_and_commit_config(
        leader,
        followers,
        ConfigLabels {
            request: "req-remove-e",
            config: "cfg-6-remove-e",
        },
        crate::reconfig::ConfigChange::RemoveVoter(NODE_E.into()),
    );
    assert_eq!(leader.membership.voters.len(), 4);
    assert_eq!(leader.membership.config_epoch, 6);
    assert_eq!(leader.membership.membership_ref, test_ref("cfg-6-remove-e"));

    // 5. RemoveVoter(node-d) -> 4 -> 3 voters (distinct config_ref, epoch 7).
    let (leader, _followers) = propose_and_commit_config(
        leader,
        followers,
        ConfigLabels {
            request: "req-remove-d",
            config: "cfg-7-remove-d",
        },
        crate::reconfig::ConfigChange::RemoveVoter(NODE_D.into()),
    );
    assert_eq!(leader.membership.voters.len(), 3);
    assert_eq!(leader.membership.config_epoch, 7);
    assert_eq!(leader.membership.membership_ref, test_ref("cfg-7-remove-d"));
    assert_ne!(test_ref("cfg-6-remove-e"), test_ref("cfg-7-remove-d"));
    assert!(leader.dynamic_membership.as_ref().expect("dyn").quorum_intersects_committed());
}

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn dynamic_3_to_4_to_5_to_4_to_3_single_server_reconfiguration_preserves_invariants() {
    let (leader, followers) = elect_dynamic_uncommitted(&[NODE_A, NODE_B, NODE_C], NODE_A);
    let (leader, followers) = commit_dynamic_noop(leader, followers);
    assert!(crate::transition::has_committed_in_current_term(&leader));

    // 1. AddLearner(node-d) -> epoch 2 (still 3 voters).
    let add_d = apply_replica_event(&leader, ReplicaEvent::ProposeConfigChange {
        request_ref: test_ref("req-add-d"),
        change: crate::reconfig::ConfigChange::AddLearner(NODE_D.into()),
        config_ref: test_ref("cfg-2-add-d"),
    })
    .expect("add learner d");

    // Overlapping reconfiguration while AddLearner(node-d) is uncommitted MUST deny fail-closed.
    let overlap = apply_replica_event(&add_d.next, ReplicaEvent::ProposeConfigChange {
        request_ref: test_ref("req-overlap"),
        change: crate::reconfig::ConfigChange::AddLearner(NODE_E.into()),
        config_ref: test_ref("cfg-overlap"),
    })
    .expect_err("overlapping uncommitted config change must deny");
    assert!(overlap.to_string().contains("at most one uncommitted configuration change"), "{overlap}");

    let (leader, followers) = replicate_dynamic_step(&add_d, followers);
    let hb = apply_replica_event(&leader, ReplicaEvent::HeartbeatTimeout).expect("commit add-d");
    let (leader, mut followers) = replicate_dynamic_step(&hb, followers);

    // Promoting node-d BEFORE it has caught up MUST deny fail-closed.
    let uncaught_err = apply_replica_event(&leader, ReplicaEvent::ProposeConfigChange {
        request_ref: test_ref("req-early-promote-d"),
        change: crate::reconfig::ConfigChange::PromoteVoter(NODE_D.into()),
        config_ref: test_ref("cfg-3-promote-d"),
    })
    .expect_err("promoting uncaught-up learner must deny");
    assert!(uncaught_err.to_string().contains("catch up"), "{uncaught_err}");

    // Onboard node-d as a learner and let it catch up through heartbeat replication.
    let learner_d = dynamic_node(NODE_D, leader.dynamic_membership.as_ref().expect("dyn").active_config().clone());
    followers.push(learner_d);
    let catchup_hb = apply_replica_event(&leader, ReplicaEvent::HeartbeatTimeout).expect("catchup d");
    let (leader, followers) = replicate_dynamic_step(&catchup_hb, followers);
    assert!(leader.dynamic_membership.as_ref().expect("dyn").learner_tracker().is_caught_up(NODE_D));

    // 2. PromoteVoter(node-d) -> 3 -> 4 voters (quorum 3), epoch 3.
    let (leader, followers) = propose_and_commit_config(
        leader,
        followers,
        ConfigLabels {
            request: "req-promote-d",
            config: "cfg-3-promote-d",
        },
        crate::reconfig::ConfigChange::PromoteVoter(NODE_D.into()),
    );
    assert_eq!(leader.membership.voters.len(), 4);
    assert_eq!(leader.membership.config_epoch, 3);
    assert_eq!(leader.membership.membership_ref, test_ref("cfg-3-promote-d"));

    assert_scale_four_to_five_and_back_to_three(leader, followers);
}

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn removed_leader_does_not_count_itself_and_steps_down_on_commit() {
    let (leader, followers) = elect_dynamic_uncommitted(&[NODE_A, NODE_B, NODE_C, NODE_D], NODE_A);
    let (leader, mut followers) = commit_dynamic_noop(leader, followers);
    assert_eq!(leader.membership.voters.len(), 4);

    // Leader node-a proposes removing ITSELF -> C_new = {node-b, node-c, node-d} (quorum = 2).
    let remove_self = apply_replica_event(&leader, ReplicaEvent::ProposeConfigChange {
        request_ref: test_ref("req-remove-leader-a"),
        change: crate::reconfig::ConfigChange::RemoveVoter(NODE_A.into()),
        config_ref: test_ref("cfg-2-no-a"),
    })
    .expect("propose self removal");
    assert_eq!(remove_self.next.role, ReplicaRole::Leader, "leader continues until removal commits");
    assert!(!remove_self.next.membership.voters.contains(&NODE_A.to_owned()));

    let removal_index = remove_self.next.log.last().expect("removal entry").index;
    let removal_cfg = remove_self
        .next
        .dynamic_membership
        .as_ref()
        .expect("dyn")
        .config_log()
        .get(&removal_index)
        .expect("cfg log")
        .clone();

    // Only ONE peer of C_new (node-b) acknowledges -> NOT a quorum of {b, c, d} because node-a
    // does NOT count itself in C_new!
    let append_b = sent_envelope_to(&remove_self, NODE_B);
    let rep_b = apply_replica_event(&followers[0], ReplicaEvent::DynamicMessage {
        envelope: append_b,
        config_entries: vec![removal_cfg.clone()],
        snapshot_config: None,
    })
    .expect("node-b replicates removal");
    followers[0] = rep_b.next.clone();
    let after_one = apply_replica_event(&remove_self.next, ReplicaEvent::Message {
        envelope: sent_envelope_to(&rep_b, NODE_A),
    })
    .expect("leader handles first ack");
    assert_eq!(after_one.next.role, ReplicaRole::Leader, "1 of 3 in C_new cannot commit removal");
    assert!(after_one.next.commit_index < removal_index);

    // SECOND peer of C_new (node-c) acknowledges -> reaches quorum 2 of {b, c, d}; removal commits
    // and node-a immediately steps down!
    let append_c = sent_envelope_to(&remove_self, NODE_C);
    let rep_c = apply_replica_event(&followers[1], ReplicaEvent::DynamicMessage {
        envelope: append_c,
        config_entries: vec![removal_cfg],
        snapshot_config: None,
    })
    .expect("node-c replicates removal");
    let after_two = apply_replica_event(&after_one.next, ReplicaEvent::Message {
        envelope: sent_envelope_to(&rep_c, NODE_A),
    })
    .expect("leader commits self removal and steps down");
    assert_eq!(after_two.next.commit_index, removal_index);
    assert_eq!(after_two.next.role, ReplicaRole::Follower);
    assert_eq!(after_two.next.leader_id, None);
    assert_eq!(after_two.next.member_role, MemberRole::Learner);
}
