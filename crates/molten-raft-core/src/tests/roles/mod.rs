//! Unit tests for explicit `MemberRole::{Voter, Learner, Witness}` semantics, odd-parity
//! `ClusterMemberConfig` validation, and `LearnerReplicationTracker`.

mod behavior;

use super::*;

#[test]
fn member_role_capabilities_distinguish_voter_learner_and_witness() {
    assert_eq!(MemberRole::Voter.as_str(), "voter");
    assert_eq!(MemberRole::Learner.as_str(), "learner");
    assert_eq!(MemberRole::Witness.as_str(), "witness");

    assert!(MemberRole::Voter.counts_for_quorum());
    assert!(MemberRole::Voter.may_initiate_election());
    assert!(MemberRole::Voter.applies_state_machine());
    assert!(MemberRole::Voter.receives_log_replication());

    assert!(!MemberRole::Learner.counts_for_quorum());
    assert!(!MemberRole::Learner.may_initiate_election());
    assert!(MemberRole::Learner.applies_state_machine());
    assert!(MemberRole::Learner.receives_log_replication());

    assert!(MemberRole::Witness.counts_for_quorum());
    assert!(!MemberRole::Witness.may_initiate_election());
    assert!(!MemberRole::Witness.applies_state_machine());
    assert!(MemberRole::Witness.receives_log_replication());
}

#[test]
fn cluster_member_config_preserves_odd_parity_quorum_and_tracks_learners_without_inflating_quorum() {
    let mem_ref = test_ref("membership-role-3");
    let binding = crate::admission::MembershipBinding {
        membership_ref: &mem_ref,
        config_epoch: 1,
        voter_count: StaticVoterCount::Three,
    };

    // Two full voters + one witness = 3 odd-parity voting members (quorum 2),
    // plus two non-voting maintenance/onboarding learners (quorum STILL 2!).
    let cfg = ClusterMemberConfig {
        membership_ref: mem_ref.clone(),
        config_epoch: 1,
        voters: vec!["node-b".into(), "node-a".into()],
        witnesses: vec!["witness-c".into()],
        learners: vec!["learner-e".into(), "learner-d".into()],
    }
    .validate(&binding)
    .expect("valid 2-voter + 1-witness + 2-learner config");

    assert_eq!(cfg.voter_count(), Some(StaticVoterCount::Three));
    assert_eq!(cfg.quorum_count(), 2);
    assert_eq!(cfg.voting_members(), vec!["node-a", "node-b", "witness-c"]);
    assert_eq!(cfg.role_of("node-a"), Some(MemberRole::Voter));
    assert_eq!(cfg.role_of("witness-c"), Some(MemberRole::Witness));
    assert_eq!(cfg.role_of("learner-d"), Some(MemberRole::Learner));
    assert_eq!(cfg.role_of("unknown"), None);
    assert_eq!(cfg.replication_targets("node-a"), vec!["learner-d", "learner-e", "node-b", "witness-c"]);

    let static_mem = cfg.to_static_membership();
    assert_eq!(static_mem.voters, vec!["node-a", "node-b", "witness-c"]);
    assert_eq!(static_mem.voter_count(), Some(StaticVoterCount::Three));

    // Reject even voting count (2 voters + 0 witnesses under StaticVoterCount::Three).
    let even = ClusterMemberConfig {
        membership_ref: mem_ref.clone(),
        config_epoch: 1,
        voters: vec!["node-a".into(), "node-b".into()],
        witnesses: vec![],
        learners: vec!["learner-c".into()],
    };
    assert!(even.validate(&binding).is_err());

    // Reject all-witness cluster (nobody eligible to lead).
    let all_witness = ClusterMemberConfig {
        membership_ref: mem_ref.clone(),
        config_epoch: 1,
        voters: vec![],
        witnesses: vec!["w1".into(), "w2".into(), "w3".into()],
        learners: vec![],
    };
    assert!(all_witness.validate(&binding).is_err());

    // Reject duplicate member across roles (voter also listed as learner).
    let dup = ClusterMemberConfig {
        membership_ref: mem_ref.clone(),
        config_epoch: 1,
        voters: vec!["node-a".into(), "node-b".into(), "node-c".into()],
        witnesses: vec![],
        learners: vec!["node-c".into()],
    };
    assert!(dup.validate(&binding).is_err());

    // Reject exceeding MAX_STATIC_LEARNERS.
    let too_many_learners = ClusterMemberConfig {
        membership_ref: mem_ref.clone(),
        config_epoch: 1,
        voters: vec!["node-a".into(), "node-b".into(), "node-c".into()],
        witnesses: vec![],
        learners: (0..=MAX_STATIC_LEARNERS).map(|i| format!("learner-{i}")).collect(),
    };
    assert!(too_many_learners.validate(&binding).is_err());
}

pub(super) fn role_envelope(state: &ReplicaState, from: &str, message: Message) -> ReplicaMessageEnvelope {
    ReplicaMessageEnvelope {
        group_binding_ref: state.profile.group_binding_ref.clone(),
        service_generation: state.profile.service_generation,
        from: from.to_string(),
        to: state.node_id.clone(),
        message,
    }
}

#[test]
fn learner_replication_tracker_tracks_catch_up_and_backtrack_independently() {
    let learners = vec!["learner-a".to_string(), "learner-b".to_string()];
    let mut tracker = LearnerReplicationTracker::new_for_learners(&learners, 10);
    assert!(!tracker.is_caught_up("learner-a"));
    assert!(tracker.caught_up_learners().is_empty());

    assert!(tracker.record_append_conflict("learner-a", 4));
    assert_eq!(tracker.progress["learner-a"].next_index, 4);
    assert!(!tracker.is_caught_up("learner-a"));

    assert!(tracker.record_append_ack("learner-a", LearnerAck {
        match_index: 7,
        leader_commit_index: 10,
    }));
    assert_eq!(tracker.progress["learner-a"].match_index, 7);
    assert_eq!(tracker.progress["learner-a"].next_index, 8);
    assert!(!tracker.is_caught_up("learner-a"));

    assert!(tracker.record_append_ack("learner-a", LearnerAck {
        match_index: 10,
        leader_commit_index: 10,
    }));
    assert!(tracker.is_caught_up("learner-a"));
    assert_eq!(tracker.caught_up_learners(), vec!["learner-a"]);
    assert!(!tracker.record_append_ack("unknown-learner", LearnerAck {
        match_index: 10,
        leader_commit_index: 10,
    }));
}
