//! Successful append responses the leader cannot use. A correct follower acknowledges at least the
//! request's prefix and at most the entries that request carried, and a leader's log only grows
//! within its term, so a stale success is either from an earlier term or below the match the
//! leader already recorded: both are ignored without effects. A current-term success outside the
//! leader's log comes from no request of this leader, such as a follower of an identically
//! configured group reached at a reused address, and is denied.

use super::*;

const INVALID_LOG_RANGE: &str = "Raft follower acknowledged an invalid log range";

fn propose(leader: &ReplicaState, label: &str) -> ReplicaTransition {
    apply_replica_event(leader, ReplicaEvent::Propose {
        request_ref: test_ref(&format!("{label}-request")),
        command_ref: test_ref(&format!("{label}-command")),
        command_schema_ref: test_ref(&format!("{label}-schema")),
    })
    .expect("leader proposal")
}

fn deliver(state: &ReplicaState, envelope: ReplicaMessageEnvelope) -> crate::denial::Result<ReplicaTransition> {
    apply_replica_event(state, ReplicaEvent::Message { envelope })
}

fn time_out(state: &ReplicaState) -> ReplicaTransition {
    apply_replica_event(state, ReplicaEvent::ElectionTimeout {
        timer_ref: state.active_election_timer_ref.clone(),
    })
    .expect("election timeout")
}

fn acknowledged_index(envelope: &ReplicaMessageEnvelope) -> u64 {
    match envelope.message {
        Message::AppendResponse {
            success: true,
            match_index,
            ..
        } => match_index,
        ref other => panic!("expected a successful append response, got {other:?}"),
    }
}

// r[verify molten.fabric_consistency.live_raft]
#[test]
fn a_reordered_success_below_the_recorded_match_is_ignored_without_effects() {
    let (leader, follower) = elect_node_a();
    let first = propose(&leader, "reordered-first");
    let early = deliver(&follower, sent_envelope_to(&first, NODE_B)).expect("first append");
    let second = propose(&first.next, "reordered-second");
    let late = deliver(&early.next, sent_envelope_to(&second, NODE_B)).expect("second append");

    let newest = deliver(&second.next, sent_envelope_to(&late, NODE_A)).expect("newest success");
    let newest_match = acknowledged_index(&sent_envelope_to(&late, NODE_A));
    assert_eq!(newest.next.match_index.get(NODE_B), Some(&newest_match));
    assert_eq!(newest.next.commit_index, newest_match);

    let delayed = sent_envelope_to(&early, NODE_A);
    assert!(acknowledged_index(&delayed) < newest_match);
    let ignored = deliver(&newest.next, delayed).expect("delayed success ignored");
    assert_eq!(ignored.next, newest.next, "the delayed success changes nothing");
    assert!(ignored.effects.is_empty(), "{:?}", ignored.effects);
}

// r[verify molten.fabric_consistency.live_raft]
#[test]
fn a_success_from_an_earlier_term_is_ignored_after_the_leader_loses_and_regains_leadership() {
    let (leader, follower) = elect_node_a();
    let proposal = propose(&leader, "earlier-term");
    let replicated = deliver(&follower, sent_envelope_to(&proposal, NODE_B)).expect("earlier-term append");
    let earlier_success = sent_envelope_to(&replicated, NODE_A);

    // Node C campaigns twice, so its second vote request carries a term above the leader's.
    let challenger = time_out(&time_out(&started_state(NODE_C)).next);
    let stepped_down =
        deliver(&proposal.next, sent_envelope_to(&challenger, NODE_A)).expect("vote request above the leader term");
    assert_eq!(stepped_down.next.role, ReplicaRole::Follower);
    let campaign = time_out(&stepped_down.next);
    let vote = deliver(&challenger.next, sent_envelope_to(&campaign, NODE_C)).expect("node C votes");
    let returned = deliver(&campaign.next, sent_envelope_to(&vote, NODE_A)).expect("node A leads again").next;
    assert_eq!(returned.role, ReplicaRole::Leader);
    assert!(returned.current_term > leader.current_term);

    let ignored = deliver(&returned, earlier_success).expect("earlier-term success ignored");
    assert_eq!(ignored.next, returned, "an earlier term's success records no match");
    assert!(ignored.effects.is_empty(), "{:?}", ignored.effects);
}

// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[test]
fn a_follower_with_a_longer_stale_log_acknowledges_only_through_the_new_leaders_batch() {
    // Node A appends two entries it never replicates, then a new leader takes over without them.
    let (stale_leader, follower_b) = elect_node_a();
    let stale = propose(&propose(&stale_leader, "unreplicated-first").next, "unreplicated-second").next;
    let campaign = time_out(&follower_b);
    let vote = deliver(&started_state(NODE_C), sent_envelope_to(&campaign, NODE_C)).expect("node C votes");
    let leader = deliver(&campaign.next, sent_envelope_to(&vote, NODE_B)).expect("node B leads").next;
    let leader_last = leader.log.last().expect("leader no-op").index;
    assert!(stale.log.last().expect("stale log").index > leader_last);

    let heartbeat = apply_replica_event(&leader, ReplicaEvent::HeartbeatTimeout).expect("heartbeat");
    let repaired = deliver(&stale, sent_envelope_to(&heartbeat, NODE_A)).expect("conflicting suffix replaced");
    let success = sent_envelope_to(&repaired, NODE_B);
    assert_eq!(acknowledged_index(&success), leader_last, "no stale entry is acknowledged");
    assert_eq!(repaired.next.log, leader.log, "the conflicting suffix is truncated");

    let accepted = deliver(&heartbeat.next, success).expect("leader accepts the acknowledgement");
    assert_eq!(accepted.next.match_index.get(NODE_A), Some(&leader_last));
    assert_eq!(accepted.next.commit_index, leader_last);
}

// r[verify molten.fabric_consistency.live_raft]
#[test]
fn a_current_term_success_beyond_the_leaders_log_is_denied() {
    // Two groups with identical node ids, profile and term: the second group's leader has only its
    // no-op when the first group's follower acknowledges a client entry.
    let (other_leader, other_follower) = elect_node_a();
    let proposal = propose(&other_leader, "other-group");
    let replicated = deliver(&other_follower, sent_envelope_to(&proposal, NODE_B)).expect("other-group append");
    let foreign = sent_envelope_to(&replicated, NODE_A);

    let (leader, _follower) = elect_node_a();
    assert!(acknowledged_index(&foreign) > leader.log.last().expect("leader no-op").index);
    let denied = deliver(&leader, foreign).expect_err("an acknowledgement beyond the log must deny");
    assert!(denied.to_string().contains(INVALID_LOG_RANGE), "{denied}");
}

// r[verify molten.fabric_consistency.live_raft]
#[test]
fn a_current_term_success_below_its_request_prefix_is_denied() {
    let (leader, follower) = elect_node_a();
    let proposal = propose(&leader, "below-prefix");
    let replicated = deliver(&follower, sent_envelope_to(&proposal, NODE_B)).expect("append");
    let mut below = sent_envelope_to(&replicated, NODE_A);
    let Message::AppendResponse {
        request_prev_log_index,
        match_index,
        ..
    } = &mut below.message
    else {
        panic!("expected an append response");
    };
    *request_prev_log_index = *match_index;
    *match_index -= NEXT_LOG_INDEX_STEP;
    let denied = deliver(&proposal.next, below).expect_err("an acknowledgement below its prefix must deny");
    assert!(denied.to_string().contains(INVALID_LOG_RANGE), "{denied}");
}
