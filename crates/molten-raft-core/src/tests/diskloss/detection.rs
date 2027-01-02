//! Fail-closed detection: a leader reports an acknowledgement its follower no longer holds, and
//! only a follower whose own log confirms the loss enters a rebuild.

use super::*;

#[derive(Clone, Copy)]
struct NoticeClaim {
    term: u64,
    acknowledged_index: u64,
    acknowledged_term: u64,
}

fn notice(leader: &ReplicaState, to: &str, claim: NoticeClaim) -> ReplicaEvent {
    ReplicaEvent::Message {
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: leader.profile.group_binding_ref.clone(),
            service_generation: leader.profile.service_generation,
            from: leader.node_id.clone(),
            to: to.to_owned(),
            message: Message::RebuildRequired {
                term: claim.term,
                leader_id: leader.node_id.clone(),
                acknowledged_index: claim.acknowledged_index,
                acknowledged_term: claim.acknowledged_term,
                config_epoch: leader.membership.config_epoch,
                fencing_epoch: leader.profile.fencing_epoch,
            },
        },
    }
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
fn a_leader_detects_a_voter_restored_without_an_acknowledged_entry_and_it_rebuilds_before_it_votes() {
    for voters in StaticVoterCount::ALL {
        let (mut cohort, lacking) = cohort_with_a_lost_acknowledgement(voters);
        assert_eq!(cohort.node(LEADER).match_index.get(WIPED), Some(&FIRST_PROPOSAL_INDEX));
        cohort.restore_as_voter(WIPED);
        cohort.heartbeat(LEADER);
        cohort.settle();
        let ReplicaRejoin::Rebuilding(rebuild) = &cohort.node(WIPED).rejoin else {
            panic!("{voters:?}: the lost acknowledgement is detected: {:?}", cohort.node(WIPED).rejoin);
        };
        assert_eq!(rebuild.cause, RebuildCause::Detected);
        let entered = cohort.planned[WIPED].iter().position(|effect| {
            *effect
                == ReplicaEffect::PersistRebuildMarker {
                    rebuild: Some(RebuildCause::Detected),
                }
        });
        let first_send = cohort.planned[WIPED].iter().position(|effect| matches!(effect, ReplicaEffect::Send { .. }));
        assert!(entered.is_some(), "{voters:?}: the marker is durable");
        assert!(entered > first_send, "{voters:?}: the failed append that exposed the loss came first");
        assert_eq!(
            cohort.node(LEADER).match_index.get(WIPED),
            Some(&INITIAL_COMMIT_INDEX),
            "the lost ack stops counting"
        );
        cohort.timeout(lacking[0]);
        cohort.settle();
        assert!(!cohort.granted_a_vote(WIPED), "{voters:?}: a detected member refuses every candidate");
        assert!(!cohort.granted_a_pre_vote(WIPED), "{voters:?}: and every pre-candidate");
    }
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
fn a_member_holding_the_acknowledged_entry_ignores_the_notice() {
    for voters in StaticVoterCount::ALL {
        let (mut cohort, _lacking) = cohort_with_a_lost_acknowledgement(voters);
        let leader = cohort.node(LEADER).clone();
        let healthy = cohort.node(WIPED).clone();
        let held = cohort.apply(
            WIPED,
            notice(&leader, WIPED, NoticeClaim {
                term: leader.current_term,
                acknowledged_index: FIRST_PROPOSAL_INDEX,
                acknowledged_term: leader.current_term,
            }),
        );
        assert!(held.effects.is_empty(), "{voters:?}: a healthy member plans nothing");
        assert_eq!(held.next, healthy, "{voters:?}: a healthy member is never moved into a rebuild");

        let older = leader.current_term;
        // A pre-vote round raises no term: the member reaches a newer one by winning an election
        // once the old leader is gone.
        cohort.lose_leader(LEADER);
        cohort.timeout(WIPED);
        cohort.settle();
        assert!(cohort.node(WIPED).current_term > older, "{voters:?}: the member moved past the notice's term");
        let stale = cohort.apply(
            WIPED,
            notice(&leader, WIPED, NoticeClaim {
                term: older,
                acknowledged_index: FIRST_PROPOSAL_INDEX + 1,
                acknowledged_term: older,
            }),
        );
        assert!(matches!(stale.next.rejoin, ReplicaRejoin::Voter), "{voters:?}: a notice of an older term is stale");
        assert!(stale.effects.is_empty());
    }
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
fn a_member_lacking_the_acknowledged_entry_enters_its_rebuild() {
    for voters in StaticVoterCount::ALL {
        let (mut cohort, _lacking) = cohort_with_a_lost_acknowledgement(voters);
        let leader = cohort.node(LEADER).clone();
        let beyond = FIRST_PROPOSAL_INDEX + NEXT_LOG_INDEX_STEP;
        let lost = cohort.apply(
            WIPED,
            notice(&leader, WIPED, NoticeClaim {
                term: leader.current_term,
                acknowledged_index: beyond,
                acknowledged_term: leader.current_term,
            }),
        );
        assert_eq!(
            lost.effects.first(),
            Some(&ReplicaEffect::PersistRebuildMarker {
                rebuild: Some(RebuildCause::Detected),
            })
        );
        assert!(matches!(&lost.next.rejoin, ReplicaRejoin::Rebuilding(rebuild) if rebuild.fence_term().is_none()));
        assert_eq!(
            (lost.next.current_term, &lost.next.log),
            (cohort.node(WIPED).current_term, &cohort.node(WIPED).log)
        );
        assert_eq!(lost.next.leader_id, None);
    }
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
fn a_notice_naming_no_acknowledged_entry_is_refused_on_the_wire() {
    let leader = committed_leader();
    let term = leader.current_term;
    for (index, acknowledged_term) in [
        (INITIAL_COMMIT_INDEX, term),
        (FIRST_PROPOSAL_INDEX, INITIAL_TERM),
        (1, term + 1),
    ] {
        let ReplicaEvent::Message { envelope } = notice(&leader, NODE_B, NoticeClaim {
            term,
            acknowledged_index: index,
            acknowledged_term,
        }) else {
            unreachable!("a notice is a message");
        };
        assert!(
            crate::transition::wire::validate_envelope(&envelope, &TestIdentity).is_err(),
            "{index}/{acknowledged_term}"
        );
    }
    let ReplicaEvent::Message { envelope } = notice(&leader, NODE_B, NoticeClaim {
        term,
        acknowledged_index: FIRST_PROPOSAL_INDEX,
        acknowledged_term: term,
    }) else {
        unreachable!("a notice is a message");
    };
    crate::transition::wire::validate_envelope(&envelope, &TestIdentity).expect("a well-formed notice");
}
