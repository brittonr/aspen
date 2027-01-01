//! A rebuilding member and pre-vote: it grants no pre-vote, its election timeout re-queries and
//! never opens a pre-vote round, and a reported leader-contact lapse changes nothing else, before
//! and after its fence.

use super::*;

/// A cohort whose wiped member is rebuilding in its floor phase (`is_fenced` false) or, after every
/// peer reported, in its fenced phase; the second value is a peer that is not the leader.
fn rebuilding(voters: StaticVoterCount, is_fenced: bool) -> (Cohort, &'static str) {
    let (mut cohort, lacking) = cohort_with_a_lost_acknowledgement(voters);
    cohort.wipe(WIPED);
    if is_fenced {
        cohort.timeout(WIPED);
        cohort.settle();
        assert!(cohort.fence_term(WIPED).is_some(), "{voters:?}: every peer reported");
    }
    assert_eq!(cohort.fence_term(WIPED).is_some(), is_fenced, "{voters:?}");
    (cohort, lacking[0])
}

/// Every sent message of `transition`.
fn sent(transition: &ReplicaTransition) -> Vec<&Message> {
    transition
        .effects
        .iter()
        .filter_map(|effect| match effect {
            ReplicaEffect::Send { envelope } => Some(&envelope.message),
            ReplicaEffect::PersistHardState { .. }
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
        .collect()
}

// r[verify molten.consensus.disk_loss_rebuild]
// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_rebuilding_member_refuses_a_pre_vote_it_would_grant_as_a_voter() {
    for (voters, is_fenced) in StaticVoterCount::ALL.into_iter().flat_map(|voters| [(voters, false), (voters, true)]) {
        let (mut cohort, candidate) = rebuilding(voters, is_fenced);
        let round = cohort.timeout(candidate);
        assert!(round.next.pre_vote.is_some(), "{voters:?}: {candidate} opens a pre-vote round");
        let request = sent_envelope_to(&round, WIPED);
        let wiped = cohort.node(WIPED).clone();
        let mut as_voter = wiped.clone();
        as_voter.rejoin = ReplicaRejoin::Voter;
        let granted = |state: &ReplicaState| {
            let answered = apply_replica_event(state, ReplicaEvent::Message {
                envelope: request.clone(),
            })
            .expect("a pre-vote is answered");
            assert_eq!(&answered.next, state, "{voters:?}: answering a pre-vote changes no state");
            let Message::PreVoteResponse { granted, .. } = sent_envelope_to(&answered, candidate).message else {
                panic!("{voters:?}: expected a pre-vote response: {:?}", answered.effects);
            };
            granted
        };
        assert!(granted(&as_voter), "{voters:?} fenced={is_fenced}: the same state as a voter grants");
        assert!(!granted(&wiped), "{voters:?} fenced={is_fenced}: a rebuilding member refuses");
    }
}

// r[verify molten.consensus.disk_loss_rebuild]
// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_rebuilding_members_timeout_re_queries_and_never_opens_a_pre_vote_round() {
    for (voters, is_fenced) in StaticVoterCount::ALL.into_iter().flat_map(|voters| [(voters, false), (voters, true)]) {
        let (mut cohort, _peer) = rebuilding(voters, is_fenced);
        let term = cohort.node(WIPED).current_term;
        let retry = cohort.timeout(WIPED);
        assert_eq!(retry.next.pre_vote, None, "{voters:?} fenced={is_fenced}: no pre-vote round opens");
        assert_eq!(retry.next.current_term, term, "{voters:?} fenced={is_fenced}: the term stays");
        assert!(cohort.is_rebuilding(WIPED), "{voters:?} fenced={is_fenced}: still rebuilding");
        let messages = sent(&retry);
        assert!(!messages.is_empty(), "{voters:?} fenced={is_fenced}: the timeout re-queries");
        assert!(
            messages.iter().all(|message| matches!(message, Message::RecoveryQuery { .. })),
            "{voters:?} fenced={is_fenced}: only recovery queries leave: {messages:?}"
        );
    }
}

// r[verify molten.consensus.disk_loss_rebuild]
// r[verify molten.consensus.raft_leader_stickiness]
#[test]
fn a_leader_contact_lapse_at_a_rebuilding_member_changes_nothing_else() {
    for voters in StaticVoterCount::ALL {
        let (mut cohort, _peer) = rebuilding(voters, false);
        let floor = cohort.node(WIPED).clone();
        let lapsed = cohort.apply(WIPED, ReplicaEvent::LeaderContactLapsed);
        assert_eq!((&lapsed.next, lapsed.effects.len()), (&floor, 0), "{voters:?}: a lapse before the fence");

        let (mut cohort, _peer) = rebuilding(voters, true);
        cohort.timeout(LEADER);
        cohort.settle();
        assert_eq!(cohort.node(LEADER).role, ReplicaRole::Leader, "{voters:?}: a fence-term leader");
        let following = cohort.node(WIPED).clone();
        assert!(following.is_leader_contact_fresh, "{voters:?}: the fenced member follows it");
        let lapsed = cohort.apply(WIPED, ReplicaEvent::LeaderContactLapsed);
        let mut expected = following.clone();
        expected.is_leader_contact_fresh = false;
        assert_eq!((&lapsed.next, lapsed.effects.len()), (&expected, 0), "{voters:?}: only the contact lapses");
        cohort.heartbeat(LEADER);
        cohort.settle();
        assert!(!cohort.is_rebuilding(WIPED), "{voters:?}: the fence-term commit still admits it");
    }
}
