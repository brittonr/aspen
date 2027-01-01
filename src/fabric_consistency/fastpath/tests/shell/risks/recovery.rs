//! Plan risks (6) and (7): the leader proposes no client command before its recovery marker
//! commits, across cascading view changes too, and a recovered command the base engine already
//! committed is deduplicated by session operation instead of being proposed again.

type Effect = crate::fabric_consistency::fastpath::shell::FastPathEffect;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;

fn request_ref(operation: &super::super::Operation) -> String {
    crate::fabric_consistency::fastpath::shell::request_ref(operation).expect("request ref")
}

/// Whether `node` ever proposed `operation` to the base engine.
fn is_proposed(trio: &super::super::solo::Trio, node: &str, operation: &super::super::Operation) -> bool {
    let request_ref = request_ref(operation);
    trio.effects.iter().any(|(id, effect)| {
        id == node && matches!(effect, Effect::Propose(proposal) if proposal.request_ref == request_ref)
    })
}

fn index_of(trio: &super::super::solo::Trio, operation: &super::super::Operation) -> Option<u64> {
    let request_ref = request_ref(operation);
    trio.log.iter().find(|entry| entry.request_ref == request_ref).map(|entry| entry.index)
}

fn marker_indexes(trio: &super::super::solo::Trio) -> Vec<u64> {
    let marker = crate::fabric_consistency::fastpath::shell::marker_schema_ref().expect("marker schema");
    trio.log
        .iter()
        .filter(|entry| entry.command_schema_ref == marker)
        .map(|entry| entry.index)
        .collect()
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn client_work_is_held_until_the_view_marker_commits() {
    let mut trio = super::super::solo::Trio::new();
    trio.elect(super::super::solo::A);
    let early = super::super::operation("session-a", 1);
    trio.submit(&early, "k1");
    assert!(
        !is_proposed(&trio, super::super::solo::A, &early),
        "no client proposal before the leader's term commits"
    );
    assert_eq!(trio.node(super::super::solo::A).counters().held, 1);

    trio.commit_all();
    trio.observe();
    trio.append_proposals();
    assert_eq!(marker_indexes(&trio).len(), 1, "the marker is proposed");
    assert!(
        !is_proposed(&trio, super::super::solo::A, &early),
        "no client proposal while the marker is uncommitted"
    );
    assert!(!trio.node(super::super::solo::A).gate().admits_new_view_work());

    trio.commit_all();
    assert!(trio.node(super::super::solo::A).gate().admits_new_view_work());
    assert!(is_proposed(&trio, super::super::solo::A, &early), "held work is released once the marker commits");
    trio.append_proposals();
    trio.commit_all();
    let marker = marker_indexes(&trio)[0];
    assert!(index_of(&trio, &early).is_some_and(|index| index > marker));
    assert_eq!(trio.deliveries_of(&early), vec![molten_fastpath_core::acceleration::tether::ExtensionDelivery {
        operation: early,
        outcome: Outcome::Committed,
    }]);
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn a_new_leader_after_an_interrupted_view_change_still_holds_client_work() {
    let mut trio = super::super::solo::Trio::new();
    trio.elect(super::super::solo::A);
    trio.commit_all();
    trio.observe();
    trio.append_proposals();
    let held_by_a = super::super::operation("session-a", 1);
    trio.submit(&held_by_a, "k1");
    // Node super::super::solo::B wins the next term without node super::super::solo::A's uncommitted
    // marker.
    trio.log.truncate(usize::try_from(trio.commit).expect("commit index"));
    trio.elect(super::super::solo::B);
    assert_eq!(
        trio.deliveries_of(&held_by_a)[0].outcome,
        Outcome::Uncertain,
        "a lost leader's held work is uncertain"
    );
    let held_by_b = super::super::operation("session-b", 1);
    trio.submit(&held_by_b, "k2");
    trio.commit_all();
    trio.observe();
    trio.append_proposals();
    assert!(
        !is_proposed(&trio, super::super::solo::B, &held_by_b),
        "the second leader holds work before its own marker"
    );

    trio.commit_all();
    trio.append_proposals();
    trio.commit_all();
    let last_marker = *marker_indexes(&trio).last().expect("second marker");
    assert!(
        !is_proposed(&trio, super::super::solo::A, &held_by_a),
        "the first leader never proposed its held work"
    );
    assert!(index_of(&trio, &held_by_b).is_some_and(|index| index > last_marker));
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn cascading_view_changes_carry_the_order_and_never_apply_a_command_twice() {
    let mut trio = super::super::solo::Trio::new();
    trio.elect_and_resume(super::super::solo::A);
    let fast = super::super::operation("session-a", 1);
    trio.submit(&fast, "k1");
    assert_eq!(trio.deliveries_of(&fast).len(), 1, "fast-committed before the base log holds it");
    assert_eq!(trio.node(super::super::solo::A).counters().fast_commits, 1);
    // The base engine never received the fast-committed command; term two recovers it.
    trio.lose_proposals();
    trio.elect(super::super::solo::A);
    trio.commit_all();
    trio.observe();
    trio.append_proposals();
    assert!(index_of(&trio, &fast).is_some(), "recovery re-proposes the fast-committed command");
    let held = super::super::operation("session-c", 1);
    trio.submit(&held, "k3");
    // Term three interrupts before the marker commits; its no-op commits the recovered command.
    trio.elect(super::super::solo::A);
    trio.commit_all();
    trio.observe();
    trio.append_proposals();
    trio.commit_all();
    let request_ref = request_ref(&fast);
    let copies = trio.log.iter().filter(|entry| entry.request_ref == request_ref).count();
    assert_eq!(copies, 1, "the recovered command is in the base log once");
    assert!(
        trio.node(super::super::solo::A).counters().recovered_duplicates >= 1,
        "the later recovery deduplicated it by session"
    );
    assert_eq!(trio.deliveries_of(&fast).len(), 1, "the extension saw it exactly once");
    let last_marker = *marker_indexes(&trio).last().expect("marker");
    let held_index = index_of(&trio, &held);
    if is_proposed(&trio, super::super::solo::A, &held) {
        assert!(held_index.is_some_and(|index| index > last_marker), "held work follows the last marker");
    }
    assert!(trio.node(super::super::solo::A).gate().admits_new_view_work());
    assert!(trio.node(super::super::solo::A).fault().is_none(), "{:?}", trio.node(super::super::solo::A).fault());
}

/// The negative fixture "new-view command before marker": a client command the leader never
/// proposed commits while its recovery is agreed. The gate refuses it and fast attempts stop.
// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn new_view_work_committed_before_the_marker_fails_validation() {
    let mut trio = super::super::solo::Trio::new();
    trio.elect(super::super::solo::A);
    trio.commit_all();
    trio.observe();
    let rogue = super::super::operation("session-rogue", 1);
    trio.append(&crate::fabric_consistency::fastpath::shell::OriginProposal {
        request_ref: request_ref(&rogue),
        command_ref: rogue.command_ref.clone(),
        command_schema_ref: super::super::command_schema(),
    });
    trio.append_proposals();
    trio.commit_all();
    let issue = molten_fastpath_core::succession::RecoveryIssue::NewViewWorkBeforeResume;
    let fault = crate::fabric_consistency::fastpath::shell::FastPathFault::Recovery(issue);
    assert_eq!(trio.node(super::super::solo::A).fault(), Some(&fault));
    let later = super::super::operation("session-a", 1);
    trio.submit(&later, "k1");
    assert_eq!(
        trio.node(super::super::solo::A).counters().fast_commits,
        0,
        "no fast commit after the failed validation"
    );
}

/// super::super::solo::A recovered command the base log does not hold yet is proposed exactly once,
/// not suppressed: deduplication applies only to session operations the base engine already
/// committed.
// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn a_recovered_command_the_base_log_lacks_is_proposed_once_and_delivered_once() {
    let mut trio = super::super::solo::Trio::new();
    trio.elect_and_resume(super::super::solo::A);
    let fast = super::super::operation("session-a", 1);
    trio.submit(&fast, "k1");
    assert_eq!(trio.node(super::super::solo::A).counters().fast_commits, 1);
    trio.lose_proposals();
    trio.elect_and_resume(super::super::solo::A);
    let request_ref = request_ref(&fast);
    let copies = trio.log.iter().filter(|entry| entry.request_ref == request_ref).count();
    assert_eq!(copies, 1, "the recovery proposed it once");
    assert_eq!(trio.node(super::super::solo::A).counters().recovered_duplicates, 0, "nothing was suppressed");
    assert!(index_of(&trio, &fast).is_some_and(|index| index < marker_indexes(&trio)[1]));
    assert_eq!(trio.deliveries_of(&fast).len(), 1, "the extension still saw it exactly once");
}
