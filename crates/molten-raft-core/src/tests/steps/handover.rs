use super::*;

#[test]
fn transfer_leadership_sends_timeout_now_when_target_is_caught_up_and_elects_target() {
    let (leader, follower_b) = elect_node_a();
    let (leader, follower_b) = commit_leader_noop(&leader, &follower_b);

    let transfer = apply_replica_event(&leader, ReplicaEvent::TransferLeadership {
        target_id: NODE_B.to_owned(),
    })
    .expect("leader transfer to caught-up follower");
    let timeout_now = sent_envelope_to(&transfer, NODE_B);
    assert!(
        matches!(timeout_now.message, Message::TimeoutNow { term, ref leader_id, .. }
            if term == leader.current_term && leader_id == NODE_A),
        "{timeout_now:?}"
    );

    let campaign = apply_replica_event(&follower_b, ReplicaEvent::Message { envelope: timeout_now })
        .expect("follower campaigns immediately on TimeoutNow");
    assert_eq!(campaign.next.role, ReplicaRole::Candidate);
    assert_eq!(campaign.next.current_term, leader.current_term + NEXT_TERM_STEP);
    assert_eq!(campaign.next.voted_for.as_deref(), Some(NODE_B));

    let vote_request = sent_envelope_to(&campaign, NODE_A);
    assert!(matches!(vote_request.message, Message::RequestVote { .. }), "{vote_request:?}");
    let voted = apply_replica_event(&leader, ReplicaEvent::Message { envelope: vote_request })
        .expect("outgoing leader votes for transferred target");
    assert_eq!(voted.next.role, ReplicaRole::Follower);
    let vote_reply = sent_envelope_to(&voted, NODE_B);
    assert!(matches!(vote_reply.message, Message::VoteResponse { granted: true, .. }), "{vote_reply:?}");
    let elected = apply_replica_event(&campaign.next, ReplicaEvent::Message { envelope: vote_reply })
        .expect("target becomes leader");
    assert_eq!(elected.next.role, ReplicaRole::Leader);
    assert_eq!(elected.next.leader_id.as_deref(), Some(NODE_B));
}

#[test]
fn transfer_leadership_replicates_lagging_target_before_timeout_now() {
    let (leader, _follower_b) = elect_node_a();
    // NODE_C has not yet received the leader no-op, so match_index[NODE_C] == 0 < last_log_index.
    let catchup = apply_replica_event(&leader, ReplicaEvent::TransferLeadership {
        target_id: NODE_C.to_owned(),
    })
    .expect("leader catches up lagging target");
    let envelope = sent_envelope_to(&catchup, NODE_C);
    assert!(
        matches!(envelope.message, Message::AppendEntries { .. }),
        "expected catch-up AppendEntries before TimeoutNow, got {envelope:?}"
    );
}

#[test]
fn transfer_leadership_denies_non_leader_and_invalid_targets() {
    let (leader, follower_b) = elect_node_a();
    assert!(
        apply_replica_event(&follower_b, ReplicaEvent::TransferLeadership {
            target_id: NODE_A.to_owned(),
        })
        .is_err()
    );
    assert!(
        apply_replica_event(&leader, ReplicaEvent::TransferLeadership {
            target_id: NODE_A.to_owned(),
        })
        .is_err()
    );
    assert!(
        apply_replica_event(&leader, ReplicaEvent::TransferLeadership {
            target_id: "unknown-voter".to_owned(),
        })
        .is_err()
    );
}

#[test]
fn timeout_now_ignores_stale_term_and_rebuilding_member() {
    let (leader, mut follower_b) = elect_node_a();
    let (leader, follower_b_synced) = commit_leader_noop(&leader, &follower_b);
    follower_b = follower_b_synced;

    let stale = ReplicaMessageEnvelope {
        group_binding_ref: leader.profile.group_binding_ref.clone(),
        service_generation: leader.profile.service_generation,
        from: NODE_A.to_owned(),
        to: NODE_B.to_owned(),
        message: Message::TimeoutNow {
            term: leader.current_term,
            leader_id: NODE_A.to_owned(),
            config_epoch: leader.membership.config_epoch,
            fencing_epoch: leader.profile.fencing_epoch,
        },
    };
    // Advance follower_b legitimately to term + 1 via a higher-term RequestVote from NODE_C.
    let higher_term_vote = ReplicaMessageEnvelope {
        group_binding_ref: leader.profile.group_binding_ref.clone(),
        service_generation: leader.profile.service_generation,
        from: NODE_C.to_owned(),
        to: NODE_B.to_owned(),
        message: Message::RequestVote {
            term: leader.current_term + NEXT_TERM_STEP,
            candidate_id: NODE_C.to_owned(),
            last_log_index: 1,
            last_log_term: leader.current_term,
            config_epoch: leader.membership.config_epoch,
            fencing_epoch: leader.profile.fencing_epoch,
        },
    };
    follower_b = apply_replica_event(&follower_b, ReplicaEvent::Message {
        envelope: higher_term_vote,
    })
    .expect("advance follower term")
    .next;
    let ignored = apply_replica_event(&follower_b, ReplicaEvent::Message {
        envelope: stale.clone(),
    })
    .expect("stale TimeoutNow ignored");
    assert_eq!(ignored.next.role, ReplicaRole::Follower);
    assert!(ignored.effects.is_empty());

    let rebuilding = crate::transition::begin_rebuild(
        &started_state(NODE_B),
        RebuildCause::EmptyStart,
        test_ref("transfer-rebuild-round"),
        &TestIdentity,
    )
    .expect("rebuilding state");
    let rebuilt_ignored = apply_replica_event(&rebuilding, ReplicaEvent::Message { envelope: stale })
        .expect("rebuilding member ignores TimeoutNow");
    assert_eq!(rebuilt_ignored.next.role, ReplicaRole::Follower);
    assert!(matches!(rebuilt_ignored.next.rejoin, ReplicaRejoin::Rebuilding(_)));
}
