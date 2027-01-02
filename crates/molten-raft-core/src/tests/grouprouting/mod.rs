//! Positive and negative tests for Raft §4.1 dynamic single-server membership reconfiguration
//! (`crate::reconfig`) and deterministic Multi-Raft group routing (`crate::multiraft`).

mod mux;

use super::*;

#[test]
fn reconfig_4_1_rejects_overlapping_uncommitted_config_changes_and_supports_rollback() {
    let mut mem = crate::reconfig::DynamicMembershipState::new_ha(
        ["aspen1".to_string(), "aspen3".to_string(), "aspen4".to_string()],
        [],
        [],
    )
    .expect("valid 3-voter HA membership");

    // First config change: AddLearner(aspen2) at log index 10, term 2.
    let transition = mem
        .propose(LogPosition { index: 10, term: 2 }, crate::reconfig::ConfigChange::AddLearner("aspen2".into()))
        .expect("first config change admitted");
    assert_eq!(transition.previous_epoch, 1);
    assert_eq!(transition.new_epoch, 2);
    assert!(mem.has_pending());
    assert!(mem.quorum_intersects_committed());

    // Any second config change before index 10 commits MUST be rejected (Raft §4.1).
    let overlap_err = mem
        .propose(LogPosition { index: 11, term: 2 }, crate::reconfig::ConfigChange::PromoteVoter("aspen2".into()))
        .expect_err("overlapping config change must be rejected");
    assert_eq!(overlap_err, crate::reconfig::ReconfigError::PendingChangeInFlight {
        pending_index: 10,
        pending_term: 2,
    });

    // Committing below pending index 10 must also be rejected.
    let early_commit = mem.commit(9).expect_err("commit before pending index must fail");
    assert_eq!(early_commit, crate::reconfig::ReconfigError::CommitIndexBeforePending {
        commit_index: 9,
        pending_index: 10,
    });

    // Simulating leader loss + log truncation back to index 9 rolls back the uncommitted change.
    assert!(mem.rollback_uncommitted(9));
    assert!(!mem.has_pending());
    assert_eq!(mem.config_epoch(), 1);
    assert_eq!(mem.role_of("aspen2"), None);

    // After rollback, a new config change at index 10 (term 3) is admitted cleanly.
    mem.propose(LogPosition { index: 10, term: 3 }, crate::reconfig::ConfigChange::AddLearner("aspen2".into()))
        .expect("re-propose after rollback");
    let committed = mem.commit(10).expect("commit pending change").expect("committed entry");
    assert_eq!(committed.log_index, 10);
    assert_eq!(committed.term, 3);
    assert!(!mem.has_pending());
    assert_eq!(mem.committed_config_epoch(), 2);
    assert_eq!(mem.role_of("aspen2"), Some(MemberRole::Learner));
}

#[test]
fn reconfig_4_1_rejects_shrinking_below_quorum_and_invalid_role_transitions() {
    let mut mem = crate::reconfig::DynamicMembershipState::new_ha(
        ["aspen1".to_string(), "aspen3".to_string(), "aspen4".to_string()],
        [],
        [],
    )
    .expect("valid 3-voter HA membership");

    let pos = LogPosition { index: 1, term: 1 };
    // Refuses demoting or removing a voter when voting cohort would drop below min_safe_voters (3).
    assert_eq!(
        mem.propose(pos, crate::reconfig::ConfigChange::DemoteToLearner("aspen3".into())),
        Err(crate::reconfig::ReconfigError::QuorumWouldDropBelowMinimum {
            current_voters: 3,
            min_voters: 3,
        })
    );
    assert_eq!(
        mem.propose(pos, crate::reconfig::ConfigChange::RemoveMember("aspen3".into())),
        Err(crate::reconfig::ReconfigError::QuorumWouldDropBelowMinimum {
            current_voters: 3,
            min_voters: 3,
        })
    );

    // Refuses PromoteVoter on unknown node or existing voter.
    assert_eq!(
        mem.propose(pos, crate::reconfig::ConfigChange::PromoteVoter("ghost".into())),
        Err(crate::reconfig::ReconfigError::UnknownMember("ghost".into()))
    );
    assert_eq!(
        mem.propose(pos, crate::reconfig::ConfigChange::PromoteVoter("aspen1".into())),
        Err(crate::reconfig::ReconfigError::NotLearner {
            node_id: "aspen1".into(),
            role: MemberRole::Voter,
        })
    );

    // Refuses AddLearner on existing member.
    assert_eq!(
        mem.propose(pos, crate::reconfig::ConfigChange::AddLearner("aspen1".into())),
        Err(crate::reconfig::ReconfigError::AlreadyMember {
            node_id: "aspen1".into(),
            role: MemberRole::Voter,
        })
    );

    // Refuses DemoteToLearner on witness or last eligible full voter.
    let mut single_voter_with_witnesses = crate::reconfig::DynamicMembershipState::new(
        ["aspen1".to_string()],
        ["witness1".to_string(), "witness2".to_string()],
        [],
        2,
    )
    .expect("1 voter + 2 witnesses");
    assert_eq!(
        single_voter_with_witnesses.propose(pos, crate::reconfig::ConfigChange::DemoteToLearner("aspen1".into())),
        Err(crate::reconfig::ReconfigError::NoEligibleLeaderWouldRemain)
    );
    assert_eq!(
        single_voter_with_witnesses.propose(pos, crate::reconfig::ConfigChange::RemoveMember("aspen1".into())),
        Err(crate::reconfig::ReconfigError::NoEligibleLeaderWouldRemain)
    );
    assert_eq!(
        single_voter_with_witnesses.propose(pos, crate::reconfig::ConfigChange::DemoteToLearner("witness1".into())),
        Err(crate::reconfig::ReconfigError::NotVoter {
            node_id: "witness1".into(),
            role: MemberRole::Witness,
        })
    );
}

#[test]
fn reconfig_4_1_zero_downtime_voter_handoff_aspen3_to_aspen2_preserves_quorum_at_every_step() {
    let mut mem = crate::reconfig::DynamicMembershipState::new_ha(
        ["aspen1".to_string(), "aspen3".to_string(), "aspen4".to_string()],
        [],
        [],
    )
    .expect("3-voter cluster");

    // Planner produces the exact expand-before-shrink single-server sequence.
    let plan = mem
        .plan_voter_handoff(crate::reconfig::VoterHandoff {
            from_voter: "aspen3",
            to_node: "aspen2",
        })
        .expect("handoff plan");
    assert_eq!(plan, vec![
        crate::reconfig::ConfigChange::AddLearner("aspen2".into()),
        crate::reconfig::ConfigChange::PromoteVoter("aspen2".into()),
        crate::reconfig::ConfigChange::DemoteToLearner("aspen3".into()),
    ]);

    // Step 1: AddLearner(aspen2)
    let step1 = mem.propose(LogPosition { index: 10, term: 2 }, plan[0].clone()).expect("add aspen2 learner");
    assert_eq!(step1.previous_voting_count, 3);
    assert_eq!(step1.new_voting_count, 3);
    assert_eq!(step1.new_quorum, 2);
    assert!(mem.quorum_intersects_committed());
    mem.commit(10).expect("commit AddLearner");

    // PromoteVoter before catch-up MUST fail closed by default (zero opt-in required).
    assert_eq!(
        mem.propose(LogPosition { index: 11, term: 2 }, plan[1].clone()),
        Err(crate::reconfig::ReconfigError::LearnerNotCaughtUp("aspen2".into()))
    );

    // Learner catches up to commit index 10.
    assert!(mem.learner_tracker_mut().record_append_ack("aspen2", LearnerAck {
        match_index: 10,
        leader_commit_index: 10,
    }));
    assert!(mem.learner_tracker().is_caught_up("aspen2"));

    // Step 2: PromoteVoter(aspen2) -> 4 voters (quorum 3); intersects 3-voter quorum (2+3 > 4).
    let step2 = mem.propose(LogPosition { index: 11, term: 2 }, plan[1].clone()).expect("promote aspen2");
    assert_eq!(step2.previous_voting_count, 3);
    assert_eq!(step2.new_voting_count, 4);
    assert_eq!(step2.previous_quorum, 2);
    assert_eq!(step2.new_quorum, 3);
    assert!(mem.quorum_intersects_committed());
    mem.commit(11).expect("commit PromoteVoter");

    // Step 3: DemoteToLearner(aspen3) -> 3 voters (quorum 2); intersects 4-voter quorum (3+2 > 4).
    let step3 = mem.propose(LogPosition { index: 12, term: 2 }, plan[2].clone()).expect("demote aspen3");
    assert_eq!(step3.previous_voting_count, 4);
    assert_eq!(step3.new_voting_count, 3);
    assert_eq!(step3.previous_quorum, 3);
    assert_eq!(step3.new_quorum, 2);
    assert!(mem.quorum_intersects_committed());
    mem.commit(12).expect("commit DemoteToLearner");

    assert_eq!(mem.role_of("aspen1"), Some(MemberRole::Voter));
    assert_eq!(mem.role_of("aspen2"), Some(MemberRole::Voter));
    assert_eq!(mem.role_of("aspen4"), Some(MemberRole::Voter));
    assert_eq!(mem.role_of("aspen3"), Some(MemberRole::Learner));
    assert_eq!(mem.quorum_count(), 2);
    assert_eq!(mem.committed_config_epoch(), 4);
}
