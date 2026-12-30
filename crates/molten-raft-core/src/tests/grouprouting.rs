//! Positive and negative tests for Raft §4.1 dynamic single-server membership reconfiguration
//! (`crate::reconfig`) and deterministic Multi-Raft group routing (`crate::multiraft`).

use super::*;

#[test]
fn raft_4_1_rejects_overlapping_uncommitted_config_changes_and_supports_rollback() {
    let mut mem = crate::reconfig::DynamicMembershipState::new_ha(
        ["aspen1".to_string(), "aspen3".to_string(), "aspen4".to_string()],
        [],
        [],
    )
    .expect("valid 3-voter HA membership");

    // First config change: AddLearner(aspen2) at log index 10, term 2.
    let transition = mem
        .propose(10, 2, crate::reconfig::ConfigChange::AddLearner("aspen2".into()))
        .expect("first config change admitted");
    assert_eq!(transition.previous_epoch, 1);
    assert_eq!(transition.new_epoch, 2);
    assert!(mem.has_pending());
    assert!(mem.quorum_intersects_committed());

    // Any second config change before index 10 commits MUST be rejected (Raft §4.1).
    let overlap_err = mem
        .propose(11, 2, crate::reconfig::ConfigChange::PromoteVoter("aspen2".into()))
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
    mem.propose(10, 3, crate::reconfig::ConfigChange::AddLearner("aspen2".into()))
        .expect("re-propose after rollback");
    let committed = mem.commit(10).expect("commit pending change").expect("committed entry");
    assert_eq!(committed.log_index, 10);
    assert_eq!(committed.term, 3);
    assert!(!mem.has_pending());
    assert_eq!(mem.committed_config_epoch(), 2);
    assert_eq!(mem.role_of("aspen2"), Some(MemberRole::Learner));
}

#[test]
fn raft_4_1_rejects_shrinking_below_quorum_and_invalid_role_transitions() {
    let mut mem = crate::reconfig::DynamicMembershipState::new_ha(
        ["aspen1".to_string(), "aspen3".to_string(), "aspen4".to_string()],
        [],
        [],
    )
    .expect("valid 3-voter HA membership");

    // Refuses demoting or removing a voter when voting cohort would drop below min_safe_voters (3).
    assert_eq!(
        mem.propose(1, 1, crate::reconfig::ConfigChange::DemoteToLearner("aspen3".into())),
        Err(crate::reconfig::ReconfigError::QuorumWouldDropBelowMinimum {
            current_voters: 3,
            min_voters: 3,
        })
    );
    assert_eq!(
        mem.propose(1, 1, crate::reconfig::ConfigChange::RemoveMember("aspen3".into())),
        Err(crate::reconfig::ReconfigError::QuorumWouldDropBelowMinimum {
            current_voters: 3,
            min_voters: 3,
        })
    );

    // Refuses PromoteVoter on unknown node or existing voter.
    assert_eq!(
        mem.propose(1, 1, crate::reconfig::ConfigChange::PromoteVoter("ghost".into())),
        Err(crate::reconfig::ReconfigError::UnknownMember("ghost".into()))
    );
    assert_eq!(
        mem.propose(1, 1, crate::reconfig::ConfigChange::PromoteVoter("aspen1".into())),
        Err(crate::reconfig::ReconfigError::NotLearner {
            node_id: "aspen1".into(),
            role: MemberRole::Voter,
        })
    );

    // Refuses AddLearner on existing member.
    assert_eq!(
        mem.propose(1, 1, crate::reconfig::ConfigChange::AddLearner("aspen1".into())),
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
        single_voter_with_witnesses.propose(1, 1, crate::reconfig::ConfigChange::DemoteToLearner("aspen1".into())),
        Err(crate::reconfig::ReconfigError::NoEligibleLeaderWouldRemain)
    );
    assert_eq!(
        single_voter_with_witnesses.propose(1, 1, crate::reconfig::ConfigChange::RemoveMember("aspen1".into())),
        Err(crate::reconfig::ReconfigError::NoEligibleLeaderWouldRemain)
    );
    assert_eq!(
        single_voter_with_witnesses.propose(1, 1, crate::reconfig::ConfigChange::DemoteToLearner("witness1".into())),
        Err(crate::reconfig::ReconfigError::NotVoter {
            node_id: "witness1".into(),
            role: MemberRole::Witness,
        })
    );
}

#[test]
fn raft_4_1_zero_downtime_voter_handoff_aspen3_to_aspen2_preserves_quorum_at_every_step() {
    let mut mem = crate::reconfig::DynamicMembershipState::new_ha(
        ["aspen1".to_string(), "aspen3".to_string(), "aspen4".to_string()],
        [],
        [],
    )
    .expect("3-voter cluster");

    // Planner produces the exact expand-before-shrink single-server sequence.
    let plan = mem.plan_voter_handoff("aspen3", "aspen2").expect("handoff plan");
    assert_eq!(plan, vec![
        crate::reconfig::ConfigChange::AddLearner("aspen2".into()),
        crate::reconfig::ConfigChange::PromoteVoter("aspen2".into()),
        crate::reconfig::ConfigChange::DemoteToLearner("aspen3".into()),
    ]);

    // Step 1: AddLearner(aspen2)
    let step1 = mem.propose(10, 2, plan[0].clone()).expect("add aspen2 learner");
    assert_eq!(step1.previous_voting_count, 3);
    assert_eq!(step1.new_voting_count, 3);
    assert_eq!(step1.new_quorum, 2);
    assert!(mem.quorum_intersects_committed());
    mem.commit(10).expect("commit AddLearner");

    // PromoteVoter before catch-up MUST fail closed by default (zero opt-in required).
    assert_eq!(
        mem.propose(11, 2, plan[1].clone()),
        Err(crate::reconfig::ReconfigError::LearnerNotCaughtUp("aspen2".into()))
    );

    // Learner catches up to commit index 10.
    assert!(mem.learner_tracker_mut().record_append_ack("aspen2", 10, 10));
    assert!(mem.learner_tracker().is_caught_up("aspen2"));

    // Step 2: PromoteVoter(aspen2) -> 4 voters (quorum 3); intersects 3-voter quorum (2+3 > 4).
    let step2 = mem.propose(11, 2, plan[1].clone()).expect("promote aspen2");
    assert_eq!(step2.previous_voting_count, 3);
    assert_eq!(step2.new_voting_count, 4);
    assert_eq!(step2.previous_quorum, 2);
    assert_eq!(step2.new_quorum, 3);
    assert!(mem.quorum_intersects_committed());
    mem.commit(11).expect("commit PromoteVoter");

    // Step 3: DemoteToLearner(aspen3) -> 3 voters (quorum 2); intersects 4-voter quorum (3+2 > 4).
    let step3 = mem.propose(12, 2, plan[2].clone()).expect("demote aspen3");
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

fn group_state(group_tag: &str) -> crate::denial::Result<ReplicaState> {
    let mut prof = profile();
    prof.group_binding_ref = test_ref(&format!("group-binding-{group_tag}"));
    prof.profile_ref = test_ref(&format!("profile-{group_tag}"));
    let cfg = crate::reconfig::MembershipConfig {
        config_epoch: 1,
        config_ref: test_ref(&format!("membership-{group_tag}")),
        voters: ["node-a", "node-b", "node-c"].into_iter().map(str::to_owned).collect(),
        witnesses: std::collections::BTreeSet::new(),
        learners: std::collections::BTreeSet::new(),
    };
    crate::admission::initial_dynamic_state(
        "node-a".into(),
        cfg,
        crate::reconfig::DEFAULT_MIN_SAFE_VOTERS,
        prof,
        &TestIdentity,
    )
}

#[test]
fn multiraft_router_isolates_terms_logs_envelopes_and_reconfig_across_groups() {
    let mut router = crate::multiraft::MultiRaftRouter::new();
    let groups = [
        (crate::multiraft::MultiRaftGroupId::ControlPlane, "control-plane"),
        (crate::multiraft::MultiRaftGroupId::Vault, "vault"),
        (crate::multiraft::MultiRaftGroupId::Schedules, "schedules"),
        (crate::multiraft::MultiRaftGroupId::Dataspace, "dataspace"),
        (crate::multiraft::MultiRaftGroupId::KilnFleet, "kiln-fleet"),
        (crate::multiraft::MultiRaftGroupId::Custom(42), "custom-42"),
    ];

    for (group_id, tag) in groups {
        let dyn_mem = crate::reconfig::DynamicMembershipState::new_ha(
            ["node-a".to_string(), "node-b".to_string(), "node-c".to_string()],
            [],
            [],
        )
        .expect("ha membership");
        router
            .register_group(group_id, group_state(tag).expect("initial group state"), Some(dyn_mem))
            .expect("register group");
    }
    assert_eq!(router.group_count(), 6);
    assert_eq!(crate::multiraft::MultiRaftGroupId::Custom(42).as_label(), "custom:42");

    // Duplicate group registration or duplicate binding_ref MUST fail.
    assert_eq!(
        router.register_group(
            crate::multiraft::MultiRaftGroupId::Vault,
            group_state("vault-dup").expect("vault-dup state"),
            None,
        ),
        Err(crate::multiraft::MultiRaftError::DuplicateGroup(crate::multiraft::MultiRaftGroupId::Vault))
    );
    assert!(matches!(
        router.register_group(
            crate::multiraft::MultiRaftGroupId::Custom(99),
            group_state("vault").expect("vault state"),
            None,
        ),
        Err(crate::multiraft::MultiRaftError::DuplicateGroupBindingRef { .. })
    ));

    // Advance Vault to term 3 and commit log entry 1 via AppendEntries routed through route_envelope.
    let vault_binding = router
        .group_state(crate::multiraft::MultiRaftGroupId::Vault)
        .expect("vault state")
        .profile
        .group_binding_ref
        .clone();
    let vault_entry = ReplicatedEntry {
        index: 1,
        term: 3,
        request_ref: test_ref("vault-req-1"),
        command_ref: test_ref("vault-cmd-1"),
        command_schema_ref: test_ref("vault-schema-1"),
    };
    let vault_envelope = ReplicaMessageEnvelope {
        group_binding_ref: vault_binding.clone(),
        service_generation: 1,
        from: "node-b".into(),
        to: "node-a".into(),
        message: Message::AppendEntries {
            term: 3,
            leader_id: "node-b".into(),
            prev_log_index: 0,
            prev_log_term: 0,
            entries: vec![vault_entry],
            leader_commit: 1,
            config_epoch: 1,
            fencing_epoch: 1,
        },
    };

    // Routing Vault's envelope explicitly to ControlPlane MUST be rejected (zero cross-group bleed).
    let mismatch = router
        .route_event(
            crate::multiraft::MultiRaftGroupId::ControlPlane,
            ReplicaEvent::Message {
                envelope: vault_envelope.clone(),
            },
            &TestIdentity,
        )
        .expect_err("cross-group envelope must be rejected");
    assert!(matches!(mismatch, crate::multiraft::MultiRaftError::GroupBindingMismatch {
        group_id: crate::multiraft::MultiRaftGroupId::ControlPlane,
        ..
    }));

    // Auto-routing delivers the envelope strictly to Vault.
    let step = router.route_envelope(vault_envelope, &TestIdentity).expect("vault envelope routed");
    assert_eq!(step.group_id, crate::multiraft::MultiRaftGroupId::Vault);
    assert_eq!(step.summary.current_term, 3);
    assert_eq!(step.summary.commit_index, 1);
    assert_eq!(step.summary.last_log_index, 1);

    // Advance Schedules independently to term 7 via RequestVote.
    let sched_binding = router
        .group_state(crate::multiraft::MultiRaftGroupId::Schedules)
        .expect("schedules state")
        .profile
        .group_binding_ref
        .clone();
    let sched_step = router
        .route_event(
            crate::multiraft::MultiRaftGroupId::Schedules,
            ReplicaEvent::Message {
                envelope: ReplicaMessageEnvelope {
                    group_binding_ref: sched_binding,
                    service_generation: 1,
                    from: "node-c".into(),
                    to: "node-a".into(),
                    message: Message::RequestVote {
                        term: 7,
                        candidate_id: "node-c".into(),
                        last_log_index: 0,
                        last_log_term: 0,
                        config_epoch: 1,
                        fencing_epoch: 1,
                    },
                },
            },
            &TestIdentity,
        )
        .expect("schedules vote");
    assert_eq!(sched_step.summary.current_term, 7);

    // Reconfigure KilnFleet membership independently without affecting any other group.
    router
        .propose_config_change(
            crate::multiraft::MultiRaftGroupId::KilnFleet,
            1,
            1,
            crate::reconfig::ConfigChange::AddLearner("node-d".into()),
        )
        .expect("kiln-fleet add learner");
    router
        .commit_config_change(crate::multiraft::MultiRaftGroupId::KilnFleet, 1)
        .expect("kiln-fleet commit");

    // Verify complete isolation across all 6 groups.
    let summaries = router.summaries();
    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::ControlPlane].current_term, 0);
    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::ControlPlane].commit_index, 0);
    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::ControlPlane].config_epoch, 1);

    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::Vault].current_term, 3);
    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::Vault].commit_index, 1);
    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::Vault].last_log_index, 1);

    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::Schedules].current_term, 7);
    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::Schedules].commit_index, 0);

    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::Dataspace].current_term, 0);
    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::KilnFleet].config_epoch, 2);
    assert_eq!(summaries[&crate::multiraft::MultiRaftGroupId::Custom(42)].current_term, 0);
}
