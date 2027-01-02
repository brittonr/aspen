//! Plan risk (5): the acceleration view is the Raft term. Frames of another term, fencing epoch, or
//! configuration epoch are dropped before they touch acceptance; an acknowledgement of another
//! acceleration view makes the attempt fall back instead of counting; and positions count commands
//! only, so the leader's election no-op and the recovery marker never take a command position.

type Frame = crate::fabric_consistency::fastpath::shell::FastPathFrame;
type Effect = crate::fabric_consistency::fastpath::shell::FastPathEffect;
type Message = crate::fabric_consistency::fastpath::shell::FastPathMessage;
type FallbackClass = molten_fastpath_core::acceleration::ledger::FallbackClass;
type Reason = molten_fastpath_core::quorate::FallbackReason;

fn sent(effects: Vec<Effect>) -> Vec<Frame> {
    effects.into_iter().filter_map(sent_frame).collect()
}

fn sent_frame(effect: Effect) -> Option<Frame> {
    let Effect::Send(frame) = effect else {
        return None;
    };
    Some(frame)
}

fn acknowledged_position(frame: &Frame) -> Option<usize> {
    let Message::Acknowledge(ack) = &frame.message else {
        return None;
    };
    Some(ack.position)
}

/// Submit through leader `super::super::solo::A`, fan the accepts out by hand, and return the
/// followers' ack frames undelivered.
fn follower_acks(trio: &mut super::super::solo::Trio, operation: &super::super::Operation, key: &str) -> Vec<Frame> {
    trio.is_holding_frames = true;
    trio.submit(operation, key);
    trio.is_holding_frames = false;
    let held = std::mem::take(&mut trio.held);
    let mut acks = Vec::with_capacity(held.len());
    for accept in held {
        let to = accept.to.clone();
        trio.node_mut(&to).on_frame(accept).expect("accept");
        acks.extend(sent(trio.node_mut(&to).drain_effects()));
    }
    acks
}

fn deliver_to_leader(trio: &mut super::super::solo::Trio, acks: Vec<Frame>) {
    for ack in acks {
        trio.node_mut(super::super::solo::A).on_frame(ack).expect("acknowledgement");
    }
    trio.route();
}

/// Rewrite the acknowledgement `super::super::solo::C` sent.
fn rewrite_c(
    acks: &mut [Frame],
    rewrite: impl Fn(&mut molten_fastpath_core::acceleration::accept::PositionedAcknowledgement),
) {
    for frame in acks.iter_mut().filter(|frame| frame.from == super::super::solo::C) {
        if let Message::Acknowledge(ack) = &mut frame.message {
            rewrite(ack);
        }
    }
}

fn accept_frame(term: u64) -> Frame {
    let operation = super::super::operation("session-a", 1);
    let command = super::super::put(&operation, "k1");
    let route = super::super::solo::FrameRoute {
        from: super::super::solo::A,
        to: super::super::solo::B,
    };
    super::super::solo::frame(route, term, Message::Accept {
        operation: Box::new(operation),
        command,
    })
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn frames_of_another_term_fencing_or_configuration_epoch_are_dropped() {
    let mut trio = super::super::solo::Trio::new();
    trio.elect_and_resume(super::super::solo::A);
    let stale_term = accept_frame(0);
    let later_term = accept_frame(2);
    let mut stale_fence = accept_frame(1);
    stale_fence.fencing_epoch = super::super::solo::FENCING_EPOCH.saturating_add(1);
    let mut stale_config = accept_frame(1);
    stale_config.config_epoch = super::super::solo::CONFIG_EPOCH.saturating_add(1);
    let follower = trio.node_mut(super::super::solo::B);
    for frame in [stale_term, later_term, stale_fence, stale_config] {
        follower.on_frame(frame).expect("dropped, not failed");
    }
    assert_eq!(follower.counters().frames_rejected, 4);
    assert_eq!(follower.counters().accepted, 0, "no dropped frame reached acceptance");
    assert!(sent(follower.drain_effects()).is_empty(), "and none was acknowledged");

    follower.on_frame(accept_frame(1)).expect("current frame");
    assert_eq!(follower.counters().accepted, 1, "the current term and epochs are accepted");
    assert_eq!(sent(follower.drain_effects()).len(), 1, "and acknowledged");
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn same_view_acknowledgements_commit_fast() {
    let mut trio = super::super::solo::Trio::new();
    trio.elect_and_resume(super::super::solo::A);
    let operation = super::super::operation("session-a", 1);
    let acks = follower_acks(&mut trio, &operation, "k1");
    assert_eq!(acks.len(), 2);
    deliver_to_leader(&mut trio, acks);
    assert_eq!(trio.node(super::super::solo::A).counters().fast_commits, 1);
    assert_eq!(trio.node(super::super::solo::A).counters().fallbacks, 0);
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn an_acknowledgement_of_another_view_makes_the_attempt_fall_back() {
    let mut trio = super::super::solo::Trio::new();
    trio.elect_and_resume(super::super::solo::A);
    let operation = super::super::operation("session-a", 1);
    let mut acks = follower_acks(&mut trio, &operation, "k1");
    rewrite_c(&mut acks, |ack| ack.acknowledgement.acceleration_view = 0);
    deliver_to_leader(&mut trio, acks);
    assert_eq!(
        trio.node(super::super::solo::A).counters().fast_commits,
        0,
        "a mixed-view attempt never commits fast"
    );
    assert_eq!(trio.node(super::super::solo::A).counters().fallbacks, 1);
    trio.elect(super::super::solo::B);
    assert_eq!(super::super::closed_fallbacks(&trio), vec![FallbackClass::Attempt(Reason::MixedView)]);
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn positions_count_commands_and_skip_the_election_no_op_and_the_marker() {
    let mut trio = super::super::solo::Trio::new();
    trio.elect_and_resume(super::super::solo::A);
    let operations = [
        super::super::operation("session-a", 1),
        super::super::operation("session-a", 2),
    ];
    let mut positions = Vec::with_capacity(operations.len().saturating_mul(2));
    for (operation, key) in operations.iter().zip(["k1", "k2"]) {
        let acks = follower_acks(&mut trio, operation, key);
        positions.extend(acks.iter().filter_map(acknowledged_position));
        deliver_to_leader(&mut trio, acks);
    }
    assert_eq!(positions, vec![1, 1, 2, 2], "acknowledged at command positions");
    trio.append_proposals();
    trio.commit_all();
    let projected: Vec<(usize, u64)> = super::super::solo::command_positions(&trio.log)
        .into_iter()
        .map(|(position, entry)| (position, entry.index))
        .collect();
    assert_eq!(projected, vec![(1, 3), (2, 4)], "the no-op and the marker hold Raft indexes 1 and 2");
    assert_eq!(trio.node(super::super::solo::A).counters().fast_commits, 2);
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn an_acknowledgement_at_the_raft_index_instead_of_the_command_position_does_not_count() {
    let mut trio = super::super::solo::Trio::new();
    trio.elect_and_resume(super::super::solo::A);
    let operation = super::super::operation("session-a", 1);
    let mut acks = follower_acks(&mut trio, &operation, "k1");
    let raft_index = trio.next_index().try_into().expect("raft index");
    rewrite_c(&mut acks, |ack| ack.position = raft_index);
    deliver_to_leader(&mut trio, acks);
    assert_eq!(
        trio.node(super::super::solo::A).counters().fast_commits,
        0,
        "split positions never reach the superquorum"
    );
    assert_eq!(trio.node(super::super::solo::A).counters().fallbacks, 1);
}
