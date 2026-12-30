//! Unit tests for explicit `MemberRole::{Voter, Learner, Witness}` semantics, odd-parity
//! `ClusterMemberConfig` validation, and `LearnerReplicationTracker`.

use super::*;
use crate::identity::ReplicaIdentity;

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

fn role_envelope(state: &ReplicaState, from: &str, message: Message) -> ReplicaMessageEnvelope {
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

    assert!(tracker.record_append_ack("learner-a", 7, 10));
    assert_eq!(tracker.progress["learner-a"].match_index, 7);
    assert_eq!(tracker.progress["learner-a"].next_index, 8);
    assert!(!tracker.is_caught_up("learner-a"));

    assert!(tracker.record_append_ack("learner-a", 10, 10));
    assert!(tracker.is_caught_up("learner-a"));
    assert_eq!(tracker.caught_up_learners(), vec!["learner-a"]);
    assert!(!tracker.record_append_ack("unknown-learner", 10, 10));
}

#[test]
fn learner_never_campaigns_or_grants_votes_and_witness_votes_without_applying_state_machine() {
    let mem = membership();
    let prof = profile();

    // 1. Learner role: ElectionTimeout re-arms timer without starting PreVote or election.
    let learner = crate::admission::initial_state_with_role(
        "node-b".into(),
        mem.clone(),
        prof.clone(),
        crate::admission::InitialRoleConfig {
            member_role: MemberRole::Learner,
            learners: alloc::collections::BTreeMap::new(),
        },
        &TestIdentity,
    )
    .expect("learner initial state");
    let timeout = crate::transition::apply_replica_event(
        &learner,
        ReplicaEvent::ElectionTimeout {
            timer_ref: learner.active_election_timer_ref.clone(),
        },
        &TestIdentity,
    )
    .expect("learner timeout");
    assert_eq!(timeout.next.role, ReplicaRole::Follower);
    assert_eq!(timeout.next.current_term, 0);
    assert!(timeout.next.pre_vote.is_none());
    assert!(!timeout.effects.iter().any(|e| matches!(e, ReplicaEffect::Send { .. })));

    // Learner denies both PreVote and RequestVote.
    let prevote_resp = crate::transition::apply_replica_event(
        &learner,
        ReplicaEvent::Message {
            envelope: role_envelope(&learner, "node-a", Message::PreVote {
                term: 1,
                candidate_id: "node-a".into(),
                round_ref: test_ref("round-1"),
                last_log_index: 0,
                last_log_term: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            }),
        },
        &TestIdentity,
    )
    .expect("learner prevote response");
    assert!(prevote_resp.effects.iter().any(|e| matches!(
        e,
        ReplicaEffect::Send { envelope }
            if matches!(envelope.message, Message::PreVoteResponse { granted: false, .. })
    )));

    let vote_resp = crate::transition::apply_replica_event(
        &learner,
        ReplicaEvent::Message {
            envelope: role_envelope(&learner, "node-a", Message::RequestVote {
                term: 1,
                candidate_id: "node-a".into(),
                last_log_index: 0,
                last_log_term: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            }),
        },
        &TestIdentity,
    )
    .expect("learner vote response");
    assert!(vote_resp.next.voted_for.is_none());
    assert!(vote_resp.effects.iter().any(|e| matches!(
        e,
        ReplicaEffect::Send { envelope }
            if matches!(envelope.message, Message::VoteResponse { granted: false, .. })
    )));

    // 2. Witness role: ElectionTimeout does NOT start campaign, but DOES grant RequestVote and
    // replicates log entries while skipping ApplyCommitted (zero state-machine weight).
    let witness = crate::admission::initial_state_with_role(
        "node-c".into(),
        mem,
        prof,
        crate::admission::InitialRoleConfig {
            member_role: MemberRole::Witness,
            learners: alloc::collections::BTreeMap::new(),
        },
        &TestIdentity,
    )
    .expect("witness initial state");
    let witness_timeout = crate::transition::apply_replica_event(
        &witness,
        ReplicaEvent::ElectionTimeout {
            timer_ref: witness.active_election_timer_ref.clone(),
        },
        &TestIdentity,
    )
    .expect("witness timeout");
    assert_eq!(witness_timeout.next.role, ReplicaRole::Follower);
    assert!(witness_timeout.next.pre_vote.is_none());
    assert!(!witness_timeout.effects.iter().any(|e| matches!(e, ReplicaEffect::Send { .. })));

    let witness_vote = crate::transition::apply_replica_event(
        &witness,
        ReplicaEvent::Message {
            envelope: role_envelope(&witness, "node-a", Message::RequestVote {
                term: 1,
                candidate_id: "node-a".into(),
                last_log_index: 0,
                last_log_term: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            }),
        },
        &TestIdentity,
    )
    .expect("witness grants vote");
    assert_eq!(witness_vote.next.voted_for.as_deref(), Some("node-a"));
    assert!(witness_vote.effects.iter().any(|e| matches!(
        e,
        ReplicaEffect::Send { envelope }
            if matches!(envelope.message, Message::VoteResponse { granted: true, .. })
    )));

    // Witness appends and commits log entries via PersistCommit, WITHOUT emitting ApplyCommitted.
    let entry = ReplicatedEntry {
        index: 1,
        term: 1,
        request_ref: test_ref("req-witness-1"),
        command_ref: test_ref("cmd-witness-1"),
        command_schema_ref: test_ref("schema-1"),
    };
    let witness_append = crate::transition::apply_replica_event(
        &witness_vote.next,
        ReplicaEvent::Message {
            envelope: role_envelope(&witness_vote.next, "node-a", Message::AppendEntries {
                term: 1,
                leader_id: "node-a".into(),
                prev_log_index: 0,
                prev_log_term: 0,
                entries: vec![entry],
                leader_commit: 1,
                config_epoch: 1,
                fencing_epoch: 1,
            }),
        },
        &TestIdentity,
    )
    .expect("witness appends and commits");
    assert_eq!(witness_append.next.commit_index, 1);
    assert!(
        witness_append
            .effects
            .iter()
            .any(|e| matches!(e, ReplicaEffect::PersistCommit { through_index: 1 }))
    );
    assert!(
        !witness_append.effects.iter().any(|e| matches!(e, ReplicaEffect::ApplyCommitted { .. })),
        "witness must NOT emit ApplyCommitted (zero state-machine weight)"
    );
}

#[test]
fn timeout_now_is_noop_for_learner_and_witness_and_witness_snapshot_skips_restore() {
    let mem = membership();
    let prof = profile();
    let learner = crate::admission::initial_state_with_role(
        "node-c".into(),
        mem.clone(),
        prof.clone(),
        crate::admission::InitialRoleConfig {
            member_role: MemberRole::Learner,
            learners: alloc::collections::BTreeMap::new(),
        },
        &TestIdentity,
    )
    .expect("learner initial state");
    let witness = crate::admission::initial_state_with_role(
        "node-c".into(),
        mem,
        prof,
        crate::admission::InitialRoleConfig {
            member_role: MemberRole::Witness,
            learners: alloc::collections::BTreeMap::new(),
        },
        &TestIdentity,
    )
    .expect("witness initial state");

    // Advance both Learner and Witness to term 1 via a leader heartbeat from node-a so
    // TimeoutNow arrives at current_term (term 1) from the current-term leader.
    let heartbeat = |state: &ReplicaState| {
        crate::transition::apply_replica_event(
            state,
            ReplicaEvent::Message {
                envelope: role_envelope(state, "node-a", Message::AppendEntries {
                    term: 1,
                    leader_id: "node-a".into(),
                    prev_log_index: 0,
                    prev_log_term: 0,
                    entries: alloc::vec::Vec::new(),
                    leader_commit: 0,
                    config_epoch: 1,
                    fencing_epoch: 1,
                }),
            },
            &TestIdentity,
        )
        .expect("heartbeat advances replica to term 1")
        .next
    };
    let learner_t1 = heartbeat(&learner);
    let witness_t1 = heartbeat(&witness);
    assert_eq!(learner_t1.current_term, 1);
    assert_eq!(witness_t1.current_term, 1);

    // TimeoutNow on Learner at current term must be a no-op (stays Follower, term unchanged, zero
    // Sends).
    let learner_timeout_now = crate::transition::apply_replica_event(
        &learner_t1,
        ReplicaEvent::Message {
            envelope: role_envelope(&learner_t1, "node-a", Message::TimeoutNow {
                term: 1,
                leader_id: "node-a".into(),
                config_epoch: 1,
                fencing_epoch: 1,
            }),
        },
        &TestIdentity,
    )
    .expect("learner ignores TimeoutNow");
    assert_eq!(learner_timeout_now.next.role, ReplicaRole::Follower);
    assert_eq!(learner_timeout_now.next.current_term, 1);
    assert!(learner_timeout_now.next.voted_for.is_none());
    assert!(
        !learner_timeout_now.effects.iter().any(|e| matches!(e, ReplicaEffect::Send { .. })),
        "learner must emit zero Send effects on TimeoutNow"
    );

    // TimeoutNow on Witness at current term must also be a no-op (stays Follower, term unchanged, zero
    // Sends).
    let witness_timeout_now = crate::transition::apply_replica_event(
        &witness_t1,
        ReplicaEvent::Message {
            envelope: role_envelope(&witness_t1, "node-a", Message::TimeoutNow {
                term: 1,
                leader_id: "node-a".into(),
                config_epoch: 1,
                fencing_epoch: 1,
            }),
        },
        &TestIdentity,
    )
    .expect("witness ignores TimeoutNow");
    assert_eq!(witness_timeout_now.next.role, ReplicaRole::Follower);
    assert_eq!(witness_timeout_now.next.current_term, 1);
    assert!(witness_timeout_now.next.voted_for.is_none());
    assert!(
        !witness_timeout_now.effects.iter().any(|e| matches!(e, ReplicaEffect::Send { .. })),
        "witness must emit zero Send effects on TimeoutNow"
    );

    // InstallSnapshot on Witness must emit PersistSnapshot WITHOUT RestoreApplicationSnapshot.
    let mut snapshot = ReplicaSnapshot {
        snapshot_ref: String::new(),
        group_binding_ref: witness.profile.group_binding_ref.clone(),
        last_included_index: 5,
        last_included_term: 1,
        application_state_ref: test_ref("app-state-5"),
        completed_requests: alloc::collections::BTreeMap::new(),
        membership_ref: witness.membership.membership_ref.clone(),
        config_epoch: witness.membership.config_epoch,
        fencing_epoch: witness.profile.fencing_epoch,
    };
    snapshot.snapshot_ref = TestIdentity.snapshot_ref(&snapshot).expect("snapshot ref");
    let witness_snap = crate::transition::apply_replica_event(
        &witness,
        ReplicaEvent::Message {
            envelope: role_envelope(&witness, "node-a", Message::InstallSnapshot {
                term: 1,
                leader_id: "node-a".into(),
                snapshot: alloc::boxed::Box::new(snapshot),
                config_epoch: 1,
                fencing_epoch: 1,
            }),
        },
        &TestIdentity,
    )
    .expect("witness installs snapshot metadata");
    assert!(
        witness_snap.effects.iter().any(|e| matches!(e, ReplicaEffect::PersistSnapshot { .. })),
        "witness must persist snapshot metadata"
    );
    assert!(
        !witness_snap.effects.iter().any(|e| matches!(e, ReplicaEffect::RestoreApplicationSnapshot { .. })),
        "witness must NOT emit RestoreApplicationSnapshot (zero state-machine weight)"
    );

    // State validation invariants fail closed on corrupted Learner/Witness states.
    let mut bad_learner = learner.clone();
    bad_learner.voted_for = Some("node-a".into());
    assert!(
        crate::transition::apply_replica_event(
            &bad_learner,
            ReplicaEvent::ElectionTimeout {
                timer_ref: bad_learner.active_election_timer_ref.clone(),
            },
            &TestIdentity,
        )
        .is_err(),
        "learner with recorded voted_for must fail state validation"
    );
    let mut bad_witness = witness;
    bad_witness.role = ReplicaRole::Candidate;
    assert!(
        crate::transition::apply_replica_event(
            &bad_witness,
            ReplicaEvent::ElectionTimeout {
                timer_ref: bad_witness.active_election_timer_ref.clone(),
            },
            &TestIdentity,
        )
        .is_err(),
        "witness in Candidate role must fail state validation"
    );
}
