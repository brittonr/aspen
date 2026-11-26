//! Reconcile planning, work queue coalescing and retry, and completion claims.

use super::support::reconcile_input;
use super::support::ref_for;
use crate::reconcile::MAX_BACKOFF_ATTEMPTS;
use crate::reconcile::MAX_EFFECT_INTENTS;
use crate::reconcile::ReconcileCompletionInput;
use crate::reconcile::ReconcilePlan;
use crate::reconcile::WorkQueueItem;
use crate::reconcile::coalesce_work_queue_item;
use crate::reconcile::evaluate_reconcile;
use crate::reconcile::schedule_retry;
use crate::reconcile::validate_reconcile_completion;

fn queue_item(terminal: bool) -> WorkQueueItem {
    WorkQueueItem {
        resource_ref: ref_for("resource"),
        generation: 1,
        causes: vec!["watch".to_string()],
        coalesced_event_refs: Vec::new(),
        retry_attempt: 0,
        backoff_profile: None,
        terminal,
        terminal_reason: None,
    }
}

fn completion(claimed_generation: u64, current_generation: u64) -> ReconcileCompletionInput {
    ReconcileCompletionInput {
        resource_ref: ref_for("resource"),
        claimed_generation,
        current_generation,
        has_admitted_plan: true,
        has_effect_receipts: Vec::new(),
        required_effect_intents: Vec::new(),
        has_status_update: true,
    }
}

#[test]
fn reconcile_noop_when_desired_matches_observed() {
    let plan = evaluate_reconcile(&reconcile_input("same-state", Some("same-state"))).expect("reconcile");
    assert!(matches!(plan, ReconcilePlan::NoOp { .. }));
}

#[test]
fn reconcile_plans_action_when_observed_missing() {
    let plan = evaluate_reconcile(&reconcile_input("desired", None)).expect("reconcile");
    let ReconcilePlan::ActionPlan { effect_intents, .. } = plan else {
        panic!("expected an action plan, got {plan:?}");
    };
    assert_eq!(effect_intents[0].kind, "create");
}

#[test]
fn reconcile_plans_update_when_observed_differs() {
    let mut input = reconcile_input("desired", Some("observed"));
    input.authority_refs = vec![ref_for("authority")];
    let plan = evaluate_reconcile(&input).expect("reconcile");
    let ReconcilePlan::ActionPlan {
        effect_intents,
        required_admission_refs,
    } = plan
    else {
        panic!("expected an action plan, got {plan:?}");
    };
    assert_eq!(effect_intents[0].kind, "update");
    assert_eq!(required_admission_refs, [ref_for("authority")]);
}

#[test]
fn reconcile_retry_budget_is_bounded() {
    let mut input = reconcile_input("desired", None);
    input.retry_attempt = MAX_BACKOFF_ATTEMPTS;
    assert!(matches!(evaluate_reconcile(&input), Ok(ReconcilePlan::ActionPlan { .. })));
    input.retry_attempt = MAX_BACKOFF_ATTEMPTS + 1;
    assert!(matches!(evaluate_reconcile(&input), Ok(ReconcilePlan::TerminalDenial { .. })));
}

#[test]
fn work_queue_coalesces_events() {
    let decision = coalesce_work_queue_item(&ref_for("resource"), 1, &["event-1".to_string(), "event-2".to_string()])
        .expect("coalesce");
    assert!(decision.pass);
    let item = decision.item.expect("queue item");
    assert_eq!(item.coalesced_event_refs.len(), 2);
    assert_eq!(item.causes, ["watch:event-1", "watch:event-2"]);
}

#[test]
fn work_queue_refuses_empty_event_set() {
    let decision = coalesce_work_queue_item(&ref_for("resource"), 1, &[]).expect("coalesce");
    assert!(!decision.pass);
    assert_eq!(decision.diagnostics, ["no events to coalesce"]);
}

#[test]
fn unbounded_retry_denies() {
    let decision = schedule_retry(&queue_item(false), "default", MAX_BACKOFF_ATTEMPTS + 1).expect("retry schedule");
    assert!(!decision.pass);
    let admitted = schedule_retry(&queue_item(false), "default", MAX_BACKOFF_ATTEMPTS).expect("retry schedule");
    assert!(admitted.pass);
}

#[test]
fn terminal_item_cannot_retry() {
    let decision = schedule_retry(&queue_item(true), "default", 1).expect("retry schedule");
    assert!(!decision.pass);
    assert_eq!(decision.diagnostics, ["cannot retry terminal item: unknown"]);
}

#[test]
fn reconcile_success_requires_effect_receipts() {
    let mut input = completion(1, 1);
    input.has_effect_receipts = vec!["receipt-for-eff-1".to_string()];
    input.required_effect_intents = vec!["eff-1".to_string(), "eff-2".to_string()];
    let decision = validate_reconcile_completion(&input);
    assert!(!decision.pass);
    assert_eq!(decision.diagnostics, ["missing effect receipt for: eff-2"]);
}

#[test]
fn stale_generation_reconcile_denies() {
    assert!(!validate_reconcile_completion(&completion(1, 2)).pass);
    assert!(validate_reconcile_completion(&completion(2, 2)).pass);
}

#[test]
fn resource_lifecycle_preflights_required_effect_intents() {
    let mut input = completion(1, 1);
    input.has_effect_receipts = vec!["receipt-for-eff".to_string()];
    input.required_effect_intents = vec!["eff".to_string(); MAX_EFFECT_INTENTS];
    let exact = validate_reconcile_completion(&input);
    assert!(exact.pass);
    assert!(exact.diagnostics.is_empty());

    input.current_generation = 2;
    input.has_effect_receipts.clear();
    let admitted_invalid = validate_reconcile_completion(&input);
    assert!(!admitted_invalid.pass);
    assert_eq!(admitted_invalid.diagnostics.len(), MAX_EFFECT_INTENTS + 1);
    assert_eq!(admitted_invalid.diagnostics[0], "stale generation: claimed 1 but current is 2");
    assert_eq!(admitted_invalid.diagnostics[1], "missing effect receipt for: eff");

    input.required_effect_intents.push("extra".to_string());
    let excess = validate_reconcile_completion(&input);
    assert!(!excess.pass);
    assert_eq!(excess.diagnostics, ["required effect intent count 129 exceeds maximum 128"]);
}
