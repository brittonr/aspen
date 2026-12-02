//! A cohort whose members all start empty (the operator's full-cohort start) is a fresh
//! incarnation: every empty member rebuilds, every report shows an empty log, and the cohort elects
//! normally, even when one member starts first and alone.

use super::*;

/// Election timeouts the first member spends alone: each query it sends is lost.
const LONELY_TIMEOUTS: usize = 3;

fn marker_cleared(cohort: &Cohort, node: &str) -> bool {
    cohort.planned[node].contains(&ReplicaEffect::PersistRebuildMarker { rebuild: None })
}

fn persisted_hard_state(cohort: &Cohort, node: &str) -> bool {
    cohort.planned[node].iter().any(|effect| matches!(effect, ReplicaEffect::PersistHardState { .. }))
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
fn a_cohort_that_starts_empty_elects_even_when_one_member_starts_first_and_alone() {
    for voters in StaticVoterCount::ALL {
        let mut cohort = Cohort::started_empty(voters);
        let members = cohort.members();
        let (first, rest) = members.split_first().expect("a cohort has members");
        cohort.stopped.extend(rest.iter().map(|node| (*node).to_owned()));
        for _ in 0..LONELY_TIMEOUTS {
            cohort.timeout(first);
            cohort.settle();
        }
        assert!(cohort.is_rebuilding(first), "{voters:?}: alone, a member waits on its floor");
        assert!(!cohort.granted_a_vote(first), "{voters:?}: and grants no vote");
        assert!(!cohort.acknowledged(first), "{voters:?}: and acknowledges nothing");

        cohort.stopped.clear();
        for node in &members {
            cohort.timeout(node);
            cohort.settle();
        }
        for node in &members {
            assert!(!cohort.is_rebuilding(node), "{voters:?}: every report was empty, so {node} is a voter");
            assert_eq!(cohort.node(node).current_term, INITIAL_TERM, "{voters:?}: a floor of 0 keeps the term");
            assert!(marker_cleared(&cohort, node), "{voters:?}: {node} clears its durable marker");
            assert!(!persisted_hard_state(&cohort, node), "{voters:?}: {node} needed no new term");
        }
        cohort.timeout(first);
        cohort.settle();
        assert_eq!(cohort.node(first).role, ReplicaRole::Leader, "{voters:?}: the fresh cohort elects");
        assert_eq!(cohort.node(first).current_term, INITIAL_TERM + NEXT_TERM_STEP);
        assert!(rest.iter().all(|node| cohort.granted_a_vote(node)), "{voters:?}: every admitted member votes");
    }
}

// r[verify molten.consensus.disk_loss_rebuild]
#[test]
fn a_member_admitted_above_a_reported_term_moves_there_durably_before_its_marker_clears() {
    for voters in StaticVoterCount::ALL {
        let mut cohort = Cohort::started_empty(voters);
        let members = cohort.members();
        let (first, rest) = members.split_first().expect("a cohort has members");
        // The first member and enough others to grant it a quorum of pre-votes are voters at once.
        let granters = &rest[..voters.quorum_total() - 1];
        for node in std::iter::once(*first).chain(granters.iter().copied()) {
            cohort.timeout(node);
            cohort.settle();
            assert!(!cohort.is_rebuilding(node), "{voters:?}: every peer reported an empty log to {node}");
        }
        let round = cohort.timeout(first);
        cohort.in_flight.clear();
        for granter in granters {
            let answer = cohort.apply(granter, ReplicaEvent::Message {
                envelope: sent_envelope_to(&round, granter),
            });
            cohort.apply(first, ReplicaEvent::Message {
                envelope: sent_envelope_to(&answer, first),
            });
        }
        cohort.in_flight.clear();
        let campaigning = cohort.node(first).current_term;
        assert_eq!(cohort.node(first).role, ReplicaRole::Candidate, "{voters:?}: its vote requests are lost");

        let second = rest[granters.len()];
        cohort.timeout(second);
        cohort.settle();
        let admitted = cohort.node(second);
        assert_eq!(admitted.rejoin, ReplicaRejoin::Voter, "{voters:?}: every log is still empty");
        assert_eq!(admitted.current_term, campaigning + NEXT_TERM_STEP, "{voters:?}: above the reported term");
        assert_eq!(admitted.voted_for, None, "{voters:?}: with no vote");
        let planned = &cohort.planned[second];
        let fenced = planned.iter().position(|effect| {
            *effect
                == ReplicaEffect::PersistHardState {
                    term: campaigning + NEXT_TERM_STEP,
                    voted_for: None,
                    is_recovery_required: false,
                }
        });
        let cleared =
            planned.iter().position(|effect| *effect == ReplicaEffect::PersistRebuildMarker { rebuild: None });
        assert!(
            fenced.zip(cleared).is_some_and(|(fenced, cleared)| fenced < cleared),
            "{voters:?}: the new term is durable before the marker clears: {planned:?}"
        );
    }
}
