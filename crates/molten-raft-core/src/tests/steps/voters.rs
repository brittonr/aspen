//! Static voter counts: majority math, start admission of exactly three or five voters, and every
//! subset of granted votes, append acknowledgements and read acknowledgements in both group sizes.

use super::*;

const MEMBERS: [&str; MAX_STATIC_VOTER_COUNT] = [NODE_A, NODE_B, NODE_C, NODE_D, NODE_E];
const MAX_DRAWN_DELIVERIES: usize = 12;

/// Node A's peers in a group of `voters`.
pub(super) fn peers(voters: StaticVoterCount) -> &'static [&'static str] {
    &MEMBERS[1..voters.voter_total()]
}

/// Every subset of `voters`' peers, as the peers it holds.
fn peer_subsets(voters: StaticVoterCount) -> Vec<Vec<&'static str>> {
    let peers = peers(voters);
    (0_u32..1 << peers.len())
        .map(|mask| peers.iter().enumerate().filter(|(bit, _)| mask & (1 << bit) != 0).map(|(_, peer)| *peer).collect())
        .collect()
}

/// Node A wins a pre-vote round with the grants of its first peers, then campaigns and the vote of
/// each peer in `granting` reaches it, in order; the others are lost. Returns node A and each
/// granting peer after its vote.
fn campaign(voters: StaticVoterCount, granting: &[&str]) -> (ReplicaState, Vec<ReplicaState>) {
    let candidate = voter_in(NODE_A, voters);
    let pre_voters: Vec<ReplicaState> =
        peers(voters)[..voters.quorum_total() - 1].iter().map(|peer| voter_in(peer, voters)).collect();
    let election = crate::tests::support::campaign(&candidate, &pre_voters.iter().collect::<Vec<_>>());
    let mut state = election.next.clone();
    let mut followers = Vec::with_capacity(granting.len());
    for peer in granting {
        let request = sent_envelope_to(&election, peer);
        let vote = apply_replica_event(&voter_in(peer, voters), ReplicaEvent::Message { envelope: request })
            .expect("peer vote");
        state = apply_replica_event(&state, ReplicaEvent::Message {
            envelope: sent_envelope_to(&vote, NODE_A),
        })
        .expect("vote response")
        .next;
        followers.retain(|follower: &ReplicaState| follower.node_id != vote.next.node_id);
        followers.push(vote.next);
    }
    assert_eq!(state.node_id, NODE_A);
    assert!(followers.len() <= granting.len());
    (state, followers)
}

/// Node A leads with every peer's vote; returns the leader and every peer.
pub(super) fn elected(voters: StaticVoterCount) -> (ReplicaState, Vec<ReplicaState>) {
    let (leader, followers) = campaign(voters, peers(voters));
    assert_eq!(leader.role, ReplicaRole::Leader);
    (leader, followers)
}

/// The leader proposes one request and the appends to `acking` reach their peers, whose responses
/// reach the leader in order. Returns the leader and the peers after they appended.
fn replicate(
    leader: &ReplicaState,
    followers: &[ReplicaState],
    acking: &[&str],
    label: &str,
) -> (ReplicaState, Vec<ReplicaState>) {
    let proposal = apply_replica_event(leader, ReplicaEvent::Propose {
        request_ref: test_ref(label),
        command_ref: test_ref(&format!("{label}-command")),
        command_schema_ref: test_ref("voter-count-schema"),
    })
    .expect("leader proposal");
    let mut state = proposal.next.clone();
    let mut updated = followers.to_vec();
    for peer in acking {
        let position = updated.iter().position(|follower| follower.node_id == *peer).expect("acking peer");
        let append = sent_envelope_to(&proposal, peer);
        let replicated = apply_replica_event(&updated[position], ReplicaEvent::Message { envelope: append })
            .expect("follower append");
        state = apply_replica_event(&state, ReplicaEvent::Message {
            envelope: sent_envelope_to(&replicated, NODE_A),
        })
        .expect("append response")
        .next;
        updated[position] = replicated.next;
    }
    assert_eq!(updated.len(), followers.len());
    assert_eq!(state.node_id, leader.node_id);
    (state, updated)
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
fn every_admitted_count_has_an_intersecting_strict_majority_quorum() {
    assert_eq!(StaticVoterCount::Three.quorum(), 2);
    assert_eq!(StaticVoterCount::Five.quorum(), 3);
    assert_eq!(StaticVoterCount::Three.minimum_step_effects(), crate::admission::MINIMUM_LIVE_REPLICA_STEP_EFFECTS);
    assert_eq!(
        StaticVoterCount::Five.minimum_step_effects(),
        crate::admission::MINIMUM_LIVE_REPLICA_STEP_EFFECTS + 2
    );
    for voters in StaticVoterCount::ALL {
        let voter_count = voters.voters();
        assert!(2 * voters.quorum() > voter_count, "two quorums of {voter_count} voters must intersect");
        assert!(
            2 * (voters.quorum() - 1) <= voter_count,
            "a quorum of {voter_count} voters must be the smallest majority"
        );
        assert_eq!(StaticVoterCount::from_voters(voter_count), Some(voters));
        assert_eq!(StaticVoterCount::of_members(voters.voter_total()), Some(voters));
        let all = 0_u32..1 << voter_count;
        let quorums = all.filter(|mask| mask.count_ones() >= voters.quorum()).collect::<Vec<_>>();
        for (left, right) in quorums.iter().flat_map(|left| quorums.iter().map(move |right| (left, right))) {
            assert_ne!(left & right, 0, "quorums {left:b} and {right:b} of {voter_count} voters are disjoint");
        }
    }
    for unadmitted in [0, 1, 2, 4, 6, 7] {
        assert_eq!(StaticVoterCount::from_voters(unadmitted), None, "{unadmitted} voters must be unadmitted");
    }
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
fn a_candidate_leads_exactly_when_its_granted_votes_form_a_quorum() {
    for voters in StaticVoterCount::ALL {
        for granting in peer_subsets(voters) {
            let (state, _followers) = campaign(voters, &granting);
            let is_quorum = granting.len() + 1 >= voters.quorum_total();
            assert_eq!(state.role == ReplicaRole::Leader, is_quorum, "{voters:?} with votes from {granting:?}");
        }
    }
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
fn a_leader_commits_exactly_when_its_acknowledgements_form_a_quorum() {
    for voters in StaticVoterCount::ALL {
        let (leader, followers) = elected(voters);
        for acking in peer_subsets(voters) {
            let (state, _followers) = replicate(&leader, &followers, &acking, "voter-count-request");
            let is_quorum = acking.len() + 1 >= voters.quorum_total();
            assert_eq!(state.commit_index >= FIRST_PROPOSAL_INDEX, is_quorum, "{voters:?} acknowledged by {acking:?}");
        }
    }
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
fn a_linearizable_read_completes_exactly_when_its_acknowledgements_form_a_quorum() {
    for voters in StaticVoterCount::ALL {
        let (leader, followers) = elected(voters);
        let (leader, followers) = replicate(&leader, &followers, peers(voters), "voter-count-read-commit");
        assert_eq!(leader.commit_index, FIRST_PROPOSAL_INDEX);
        for acking in peer_subsets(voters) {
            let pending = apply_replica_event(&leader, ReplicaEvent::Read {
                request_ref: test_ref("voter-count-read"),
                mode: ReadMode::Linearizable,
            })
            .expect("read probe");
            let mut state = pending.next.clone();
            let mut is_completed = false;
            for peer in &acking {
                let follower = followers.iter().find(|follower| follower.node_id == *peer).expect("acking peer");
                let acknowledged = apply_replica_event(follower, ReplicaEvent::Message {
                    envelope: sent_envelope_to(&pending, peer),
                })
                .expect("read acknowledgement");
                let step = apply_replica_event(&state, ReplicaEvent::Message {
                    envelope: sent_envelope_to(&acknowledged, NODE_A),
                })
                .expect("leader read step");
                is_completed |= step.effects.iter().any(|effect| matches!(effect, ReplicaEffect::ReadOutcome { .. }));
                state = step.next;
            }
            let is_quorum = acking.len() + 1 >= voters.quorum_total();
            assert_eq!(is_completed, is_quorum, "{voters:?} read acknowledged by {acking:?}");
        }
    }
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[hegel::test(test_cases = 64)]
fn hegel_duplicated_and_reordered_votes_count_each_voter_once(tc: hegel::TestCase) {
    let voters = StaticVoterCount::ALL[tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(1))];
    let peers = peers(voters);
    let delivery_count = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(MAX_DRAWN_DELIVERIES));
    let deliveries = (0..delivery_count)
        .map(|_| peers[tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(peers.len() - 1))])
        .collect::<Vec<_>>();
    let (state, _followers) = campaign(voters, &deliveries);
    let distinct = deliveries.iter().collect::<std::collections::BTreeSet<_>>().len();
    assert_eq!(state.role == ReplicaRole::Leader, distinct + 1 >= voters.quorum_total());
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[hegel::test(test_cases = 64)]
fn hegel_duplicated_and_reordered_append_acknowledgements_count_each_voter_once(tc: hegel::TestCase) {
    let voters = StaticVoterCount::ALL[tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(1))];
    let peers = peers(voters);
    let delivery_count = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(MAX_DRAWN_DELIVERIES));
    let deliveries = (0..delivery_count)
        .map(|_| peers[tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(peers.len() - 1))])
        .collect::<Vec<_>>();
    let (leader, followers) = elected(voters);
    let (state, _followers) = replicate(&leader, &followers, &deliveries, "drawn-acknowledgement-request");
    let distinct = deliveries.iter().collect::<std::collections::BTreeSet<_>>().len();
    assert_eq!(state.commit_index >= FIRST_PROPOSAL_INDEX, distinct + 1 >= voters.quorum_total());
}
