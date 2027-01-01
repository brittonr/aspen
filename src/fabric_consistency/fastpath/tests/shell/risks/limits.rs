//! The tracking bound fails closed to the original path. Below it every submission takes a durable
//! fast acceptance and a fast attempt; past it a submission goes to the base engine alone, with no
//! acceptance, fan-out, or attempt, is delivered exactly once when the base log commits it, and a
//! later view change still recovers and resumes. super::super::solo::A started service binds the
//! 65,536-operation bound (`harness`); these tests bind a small one so the bound is reachable.

type Effect = crate::fabric_consistency::fastpath::shell::FastPathEffect;
type Message = crate::fabric_consistency::fastpath::shell::FastPathMessage;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;

const SMALL_BOUND: usize = 2;

fn request_ref(operation: &super::super::Operation) -> String {
    crate::fabric_consistency::fastpath::shell::request_ref(operation).expect("request ref")
}

/// Accept frames the group fanned out for `operation`.
fn accept_frames(trio: &super::super::solo::Trio, operation: &super::super::Operation) -> usize {
    let is_accept = |effect: &Effect| {
        matches!(effect, Effect::Send(frame)
            if matches!(&frame.message, Message::Accept { operation: sent, .. } if **sent == *operation))
    };
    trio.effects.iter().filter(|(_, effect)| is_accept(effect)).count()
}

/// Base proposals `node` made for `operation`.
fn proposals_of(trio: &super::super::solo::Trio, node: &str, operation: &super::super::Operation) -> usize {
    let request_ref = request_ref(operation);
    let is_proposal =
        |effect: &Effect| matches!(effect, Effect::Propose(proposal) if proposal.request_ref == request_ref);
    trio.effects.iter().filter(|(id, effect)| id == node && is_proposal(effect)).count()
}

fn committed(
    operation: &super::super::Operation,
) -> Vec<molten_fastpath_core::acceleration::tether::ExtensionDelivery> {
    vec![molten_fastpath_core::acceleration::tether::ExtensionDelivery {
        operation: operation.clone(),
        outcome: Outcome::Committed,
    }]
}

/// super::super::solo::A resumed group with the small bound and two fast-committed operations on
/// the leader.
fn at_bound() -> (super::super::solo::Trio, [super::super::Operation; 2]) {
    let mut trio = super::super::solo::Trio::build(SMALL_BOUND, &[]);
    trio.elect_and_resume(super::super::solo::A);
    let operations = [
        super::super::operation("session-a", 1),
        super::super::operation("session-a", 2),
    ];
    for (operation, key) in operations.iter().zip(["k1", "k2"]) {
        trio.submit(operation, key);
    }
    trio.append_proposals();
    trio.commit_all();
    (trio, operations)
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn below_the_tracking_bound_every_submission_takes_the_fast_path() {
    let (trio, operations) = at_bound();
    let leader = trio.node(super::super::solo::A);
    assert!(leader.fault().is_none(), "{:?}", leader.fault());
    assert_eq!(leader.counters().fast_commits, 2);
    assert_eq!(leader.counters().original_only, 0);
    assert_eq!(leader.accepted(), operations.to_vec());
    for operation in &operations {
        assert_eq!(accept_frames(&trio, operation), 2, "fanned out to both followers");
        assert_eq!(trio.deliveries_of(operation), committed(operation), "delivered once");
    }
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn past_the_tracking_bound_a_submission_fails_closed_to_the_original_path() {
    let (mut trio, operations) = at_bound();
    let over = super::super::operation("session-a", 3);
    trio.submit(&over, "k3");
    let leader = trio.node(super::super::solo::A);
    assert_eq!(leader.fault(), Some(&crate::fabric_consistency::fastpath::shell::FastPathFault::TrackingBound));
    assert_eq!(leader.counters().original_only, 1);
    assert_eq!(proposals_of(&trio, super::super::solo::A, &over), 1, "the base engine still receives it, once");
    assert_eq!(accept_frames(&trio, &over), 0, "no fast fan-out past the bound");
    for id in [super::super::solo::A, super::super::solo::B, super::super::solo::C] {
        assert_eq!(trio.node(id).accepted(), operations.to_vec(), "no durable fast acceptance on {id}");
    }
    assert!(trio.deliveries_of(&over).is_empty(), "nothing is delivered before the base log commits it");

    trio.append_proposals();
    trio.commit_all();
    assert_eq!(trio.deliveries_of(&over), committed(&over), "the original path delivers it exactly once");
    assert_eq!(trio.node(super::super::solo::A).counters().fast_commits, 2, "no fast commit past the bound");
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn a_view_change_after_the_bound_still_recovers_and_serves_the_original_path() {
    let (mut trio, _) = at_bound();
    let over = super::super::operation("session-a", 3);
    trio.submit(&over, "k3");
    trio.append_proposals();
    trio.commit_all();

    trio.elect_and_resume(super::super::solo::B);
    assert!(trio.node(super::super::solo::B).gate().admits_new_view_work(), "recovery resumes the next view");
    let request_ref = request_ref(&over);
    assert_eq!(trio.log.iter().filter(|entry| entry.request_ref == request_ref).count(), 1);
    let later = super::super::operation("session-b", 1);
    trio.submit(&later, "k4");
    trio.append_proposals();
    trio.commit_all();
    assert_eq!(trio.deliveries_of(&later), committed(&later), "the bounded leader still serves clients");
    assert_eq!(trio.node(super::super::solo::B).counters().fast_commits, 0);
}
