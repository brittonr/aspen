//! The five-voter profile: start admission of exactly five voters, refusal of four, six and mixed
//! counts, a commit with two voters down, and snapshot catch-up of a voter that missed it.

use super::*;

fn voters(names: &[&str]) -> StaticMembership {
    StaticMembership {
        voters: names.iter().map(|name| (*name).to_owned()).collect(),
        ..membership()
    }
}

fn admit(membership: StaticMembership, count: StaticVoterCount) -> crate::denial::Result<StaticMembership> {
    let membership_ref = test_ref("membership");
    crate::admission::validate_membership(NODE_A, membership, &membership_binding(&membership_ref, count))
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
fn start_admission_binds_exactly_the_profile_voter_count() {
    let five = admit(five_voter_membership(), StaticVoterCount::Five).expect("five voters admitted");
    assert_eq!(five.voters, [NODE_A, NODE_B, NODE_C, NODE_D, NODE_E]);
    let three = admit(membership(), StaticVoterCount::Three).expect("three voters admitted");
    assert_eq!(three.voters, [NODE_A, NODE_B, NODE_C]);
    let four = voters(&[NODE_A, NODE_B, NODE_C, NODE_D]);
    let six = voters(&[NODE_A, NODE_B, NODE_C, NODE_D, NODE_E, "node-f"]);
    let denials = [
        (four.clone(), StaticVoterCount::Three, 3),
        (four, StaticVoterCount::Five, 5),
        (six.clone(), StaticVoterCount::Three, 3),
        (six, StaticVoterCount::Five, 5),
        (five_voter_membership(), StaticVoterCount::Three, 3),
        (membership(), StaticVoterCount::Five, 5),
    ];
    for (membership, count, required) in denials {
        let voter_count = membership.voters.len();
        let error = admit(membership, count).expect_err("a voter count outside the profile must deny");
        assert_eq!(error, crate::denial::ReplicaError::VoterCount { required }, "{voter_count} voters under {count:?}");
        assert_eq!(error.class(), crate::denial::ReplicaErrorClass::Invalid);
    }
    let mut duplicate = five_voter_membership();
    duplicate.voters[1] = NODE_A.to_owned();
    let error = admit(duplicate, StaticVoterCount::Five).expect_err("a duplicate voter must deny");
    assert!(error.to_string().contains("duplicate voter"));
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
fn the_effect_bound_admits_a_complete_step_of_the_bound_group_only() {
    let mut profile = profile();
    profile.max_effects_per_step = StaticVoterCount::Three.minimum_step_effects();
    crate::admission::validate_profile(&profile, StaticVoterCount::Three).expect("three-voter minimum admitted");
    let error = crate::admission::validate_profile(&profile, StaticVoterCount::Five)
        .expect_err("a three-voter effect bound cannot hold a five-voter step");
    assert!(error.to_string().contains("effect bound"));
    profile.max_effects_per_step = StaticVoterCount::Five.minimum_step_effects();
    crate::admission::validate_profile(&profile, StaticVoterCount::Five).expect("five-voter minimum admitted");
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
fn a_step_from_a_state_outside_the_admitted_counts_denies_without_effects() {
    for size in [4, 6] {
        let mut state = voter_in(NODE_A, StaticVoterCount::Five);
        state.membership.voters = [NODE_A, NODE_B, NODE_C, NODE_D, NODE_E, "node-f"][..size]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        let error = apply_replica_event(&state, ReplicaEvent::ElectionTimeout {
            timer_ref: state.active_election_timer_ref.clone(),
        })
        .expect_err("an unadmitted voter count must deny");
        assert!(error.to_string().contains("invalid static membership"), "{size} voters");
    }
}

/// Node A leads the five-voter group with the pre-votes and votes of B and C; D and E never answer.
fn lead_without_d_and_e() -> (ReplicaState, Vec<ReplicaState>) {
    let candidate = voter_in(NODE_A, StaticVoterCount::Five);
    let granters = [NODE_B, NODE_C].map(|peer| voter_in(peer, StaticVoterCount::Five));
    let election = campaign(&candidate, &[&granters[0], &granters[1]]);
    let mut leader = election.next.clone();
    let mut followers = Vec::with_capacity(2);
    for peer in [NODE_B, NODE_C] {
        let vote = apply_replica_event(&voter_in(peer, StaticVoterCount::Five), ReplicaEvent::Message {
            envelope: sent_envelope_to(&election, peer),
        })
        .expect("peer vote");
        leader = apply_replica_event(&leader, ReplicaEvent::Message {
            envelope: sent_envelope_to(&vote, NODE_A),
        })
        .expect("vote response")
        .next;
        followers.push(vote.next);
    }
    assert_eq!(leader.role, ReplicaRole::Leader);
    assert_eq!(followers.len(), 2);
    (leader, followers)
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
fn five_voters_commit_with_two_down_and_catch_a_lagging_voter_up_from_a_snapshot() {
    let (leader, followers) = lead_without_d_and_e();
    let proposal = apply_replica_event(&leader, ReplicaEvent::Propose {
        request_ref: test_ref("five-voter-request"),
        command_ref: test_ref("five-voter-command"),
        command_schema_ref: test_ref("five-voter-schema"),
    })
    .expect("leader proposal");
    let mut leader = proposal.next.clone();
    for follower in &followers {
        assert_eq!(leader.commit_index, INITIAL_COMMIT_INDEX, "two of five voters cannot commit");
        let replicated = apply_replica_event(follower, ReplicaEvent::Message {
            envelope: sent_envelope_to(&proposal, &follower.node_id),
        })
        .expect("follower append");
        leader = apply_replica_event(&leader, ReplicaEvent::Message {
            envelope: sent_envelope_to(&replicated, NODE_A),
        })
        .expect("append response")
        .next;
    }
    assert_eq!(leader.commit_index, FIRST_PROPOSAL_INDEX, "three of five voters commit");

    let snapshot = apply_replica_event(&leader, ReplicaEvent::CreateSnapshot {
        application_state_ref: test_ref("five-voter-application-state"),
    })
    .expect("leader snapshot");
    let heartbeat = apply_replica_event(&snapshot.next, ReplicaEvent::HeartbeatTimeout).expect("snapshot heartbeat");
    for lagging in [NODE_D, NODE_E] {
        let install = sent_envelope_to(&heartbeat, lagging);
        assert!(matches!(&install.message, Message::InstallSnapshot { .. }));
        let installed = apply_replica_event(&voter_in(lagging, StaticVoterCount::Five), ReplicaEvent::Message {
            envelope: install,
        })
        .expect("lagging voter installs the snapshot");
        assert_eq!(installed.next.commit_index, FIRST_PROPOSAL_INDEX);
        let accepted = apply_replica_event(&heartbeat.next, ReplicaEvent::Message {
            envelope: sent_envelope_to(&installed, NODE_A),
        })
        .expect("leader snapshot acknowledgement");
        assert_eq!(accepted.next.match_index.get(lagging), Some(&FIRST_PROPOSAL_INDEX));
    }
}

// r[verify molten.consensus.raft_pending_read_reprobe]
#[test]
fn a_heartbeat_reprobes_only_the_voters_that_have_not_acknowledged_a_read() {
    let (leader, followers) = lead_without_d_and_e();
    let proposal = apply_replica_event(&leader, ReplicaEvent::Propose {
        request_ref: test_ref("five-voter-read-commit"),
        command_ref: test_ref("five-voter-read-command"),
        command_schema_ref: test_ref("five-voter-schema"),
    })
    .expect("leader proposal");
    let mut leader = proposal.next.clone();
    let mut replicas = Vec::with_capacity(followers.len());
    for follower in &followers {
        let replicated = apply_replica_event(follower, ReplicaEvent::Message {
            envelope: sent_envelope_to(&proposal, &follower.node_id),
        })
        .expect("follower append");
        leader = apply_replica_event(&leader, ReplicaEvent::Message {
            envelope: sent_envelope_to(&replicated, NODE_A),
        })
        .expect("append response")
        .next;
        replicas.push(replicated.next);
    }
    let read_ref = test_ref("five-voter-read");
    let read = apply_replica_event(&leader, ReplicaEvent::Read {
        request_ref: read_ref.clone(),
        mode: ReadMode::Linearizable,
    })
    .expect("leader read");
    // Node B acknowledges; with A that is two of the three acknowledgements the quorum needs.
    let acknowledged = apply_replica_event(&replicas[0], ReplicaEvent::Message {
        envelope: sent_envelope_to(&read, NODE_B),
    })
    .expect("node B acknowledgement");
    let partial = apply_replica_event(&read.next, ReplicaEvent::Message {
        envelope: sent_envelope_to(&acknowledged, NODE_A),
    })
    .expect("partial acknowledgement");
    assert!(
        partial.next.pending_reads.contains_key(&read_ref),
        "two of five acknowledgements keep the read pending"
    );

    let heartbeat = apply_replica_event(&partial.next, ReplicaEvent::HeartbeatTimeout).expect("leader heartbeat");
    let reprobed: Vec<&str> = heartbeat
        .effects
        .iter()
        .filter_map(|effect| match effect {
            ReplicaEffect::Send { envelope } if matches!(envelope.message, Message::ReadProbe { .. }) => {
                Some(envelope.to.as_str())
            }
            ReplicaEffect::Send { .. }
            | ReplicaEffect::PersistHardState { .. }
            | ReplicaEffect::PersistRebuildMarker { .. }
            | ReplicaEffect::PersistEntries { .. }
            | ReplicaEffect::FlushLog { .. }
            | ReplicaEffect::PersistCommit { .. }
            | ReplicaEffect::PersistSnapshot { .. }
            | ReplicaEffect::ArmElectionTimer { .. }
            | ReplicaEffect::ArmHeartbeatTimer
            | ReplicaEffect::RestoreApplicationSnapshot { .. }
            | ReplicaEffect::ApplyCommitted { .. }
            | ReplicaEffect::ProposalOutcome { .. }
            | ReplicaEffect::ReadOutcome { .. }
            | ReplicaEffect::LifecycleChanged { .. } => None,
        })
        .collect();
    assert_eq!(reprobed, [NODE_C, NODE_D, NODE_E]);
}
