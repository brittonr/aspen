use super::*;

type TestCase = hegel::TestCase;

#[hegel::test(test_cases = 16)]
fn hegel_promise_pipeline_ordering_bounds_and_terminal_cleanup(tc: TestCase) {
    let queue_len = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(4));
    let queue = (0..queue_len)
        .map(|index| {
            crate::RuntimePromisePipelineEntry::new(index + 1, vat_test_ref(&format!("target-{index}")), "call")
        })
        .collect::<Vec<_>>();
    let pending = crate::evaluate_promise_pipeline(&crate::RuntimePromisePipelineState::new(
        crate::RuntimePromiseState::pending("promise:hegel"),
        self::types::PIPELINE_MAX_QUEUE,
        queue,
    ));
    assert_eq!(pending.receipt.decision, crate::PredicateDecision::Pass);

    let overflow_len = tc.draw(hegel::generators::integers::<u64>().min_value(5).max_value(8));
    let overflow_queue = (0..overflow_len)
        .map(|index| {
            crate::RuntimePromisePipelineEntry::new(index + 1, vat_test_ref(&format!("overflow-{index}")), "call")
        })
        .collect::<Vec<_>>();
    let overflow = crate::evaluate_promise_pipeline(&crate::RuntimePromisePipelineState::new(
        crate::RuntimePromiseState::pending("promise:overflow"),
        self::types::PIPELINE_MAX_QUEUE,
        overflow_queue,
    ));
    assert_eq!(overflow.receipt.decision, crate::PredicateDecision::Deny);

    let terminal = crate::evaluate_promise_pipeline(&crate::RuntimePromisePipelineState::new(
        crate::RuntimePromiseState::broken("promise:terminal", "causal failure", Vec::new()),
        self::types::PIPELINE_MAX_QUEUE,
        vec![crate::RuntimePromisePipelineEntry::new(
            1,
            vat_test_ref("stale-terminal"),
            "late-call",
        )],
    ));
    assert_eq!(terminal.receipt.decision, crate::PredicateDecision::Deny);
}
#[hegel::test(test_cases = 16)]
fn hegel_actormap_commit_and_rollback_invariants(tc: TestCase) {
    let spawn_count = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(4));
    let before = sorted_refs(vec![vat_test_ref("root"), vat_test_ref("helper")]);
    let spawned =
        sorted_refs((0..spawn_count).map(|index| vat_test_ref(&format!("spawned-{index}"))).collect::<Vec<_>>());
    let after = sorted_refs(before.iter().cloned().chain(spawned.iter().cloned()).collect());
    let committed = crate::evaluate_actormap_transaction(&crate::RuntimeActormapTransactionState {
        outcome: crate::RuntimeActormapTransactionOutcome::Committed,
        before_object_refs: before.clone(),
        after_object_refs: after.clone(),
        spawned_object_refs: spawned.clone(),
        removed_object_refs: Vec::new(),
        visible_object_refs: after,
        used_object_refs: vec![before[0].clone()],
    });
    assert_eq!(committed.receipt.decision, crate::PredicateDecision::Pass);

    let rollback = crate::evaluate_actormap_transaction(&crate::RuntimeActormapTransactionState {
        outcome: crate::RuntimeActormapTransactionOutcome::RolledBack,
        before_object_refs: before.clone(),
        after_object_refs: before.clone(),
        spawned_object_refs: spawned.clone(),
        removed_object_refs: Vec::new(),
        visible_object_refs: before.clone(),
        used_object_refs: Vec::new(),
    });
    assert_eq!(rollback.receipt.decision, crate::PredicateDecision::Pass);

    let leaked_spawn = crate::evaluate_actormap_transaction(&crate::RuntimeActormapTransactionState {
        outcome: crate::RuntimeActormapTransactionOutcome::RolledBack,
        before_object_refs: before.clone(),
        after_object_refs: before,
        spawned_object_refs: spawned.clone(),
        removed_object_refs: Vec::new(),
        visible_object_refs: spawned,
        used_object_refs: Vec::new(),
    });
    assert_eq!(leaked_spawn.receipt.decision, crate::PredicateDecision::Deny);
}

fn vat_test_ref(label: &str) -> String {
    self::types::canonical_hash(&self::types::string(format!("vat-test:{label}"))).expect("vat test ref")
}
