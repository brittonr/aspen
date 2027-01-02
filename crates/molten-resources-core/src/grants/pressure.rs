//! Deterministic backpressure: mailbox overflow, assertion and adapter bounds, round-robin
//! scheduling, and job-stage placement. Nothing is dropped silently; every refusal is receipted.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Enqueue `message_ref` unless the mailbox already holds `max_slots` messages; an overflow is
/// reported, never dropped.
pub fn apply_mailbox_backpressure(queue: &[String], message_ref: &str, max_slots: u64) -> Result<MailboxDecision> {
    require_ref(message_ref, FieldLabel("mailbox message ref"))?;
    ensure_within_bound(max_slots, BoundCap(MAX_RESOURCE_SEQUENCE_ITEMS_U64), "mailbox slots")?;
    let queue_len = count_to_u64(queue.len(), "mailbox queue")?;
    ensure_within_bound(queue_len, BoundCap(MAX_RESOURCE_SEQUENCE_ITEMS_U64), "mailbox queue")?;
    let mut next = queue.to_vec();
    let is_accepted = queue_len < max_slots;
    let overflow = if is_accepted {
        check_sequence_addition(next.len(), "mailbox queue")?;
        next.push(message_ref.to_string());
        None
    } else {
        Some(message_ref.to_string())
    };
    let next_len = count_to_u64(next.len(), "mailbox queue")?;
    let receipt_value = resource_receipt_value(&ReceiptValueInput {
        operation: "mailbox-enqueue",
        decision: if is_accepted { "pass" } else { "throttle" },
        grant_ref: "mailbox",
        kind: KIND_MAILBOX_SLOTS,
        requested: 1,
        consumed: u64::from(is_accepted),
        remaining: max_slots.saturating_sub(next_len),
        diagnostics: &[if is_accepted { "queued" } else { "mailbox-full" }],
        consumption_ref: None,
    });
    debug_assert_eq!(is_accepted, overflow.is_none());
    debug_assert_eq!(next.len(), queue.len().saturating_add(usize::from(is_accepted)));
    Ok(MailboxDecision {
        accepted: is_accepted,
        queue: next,
        overflow,
        receipt_value,
    })
}

/// Inputs for checking whether an additional assertion fits within `max_assertions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssertionBoundInput<'a> {
    pub current: u64,
    pub max_assertions: u64,
    pub assertion_ref: &'a str,
}

/// Inputs for checking whether an adapter's requested budget fits within `budget_cap`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdapterBudgetInput<'a> {
    pub kind: &'a str,
    pub requested: u64,
    pub budget_cap: u64,
    pub context: &'a str,
}

/// Admit one more assertion unless `current` already reaches `max_assertions`.
pub fn enforce_assertion_bound(input: AssertionBoundInput<'_>) -> Result<ResourceDecision> {
    let AssertionBoundInput {
        current,
        max_assertions,
        assertion_ref,
    } = input;
    require_ref(assertion_ref, FieldLabel("assertion ref"))?;
    ensure_within_bound(current, BoundCap(MAX_RESOURCE_SEQUENCE_ITEMS_U64), "current assertions")?;
    ensure_within_bound(max_assertions, BoundCap(MAX_RESOURCE_SEQUENCE_ITEMS_U64), "assertion limit")?;
    let is_over_limit = current.saturating_add(1) > max_assertions;
    let admitted_increment = u64::from(!is_over_limit);
    let remaining = max_assertions.saturating_sub(current.saturating_add(admitted_increment));
    let decision = if is_over_limit { "deny" } else { "pass" };
    let receipt_value = resource_receipt_value(&ReceiptValueInput {
        operation: "assertion-bound",
        decision,
        grant_ref: assertion_ref,
        kind: KIND_ASSERTIONS,
        requested: 1,
        consumed: admitted_increment,
        remaining,
        diagnostics: &[if is_over_limit {
            "assertion-limit"
        } else {
            "assertion-admitted"
        }],
        consumption_ref: None,
    });
    debug_assert_eq!(decision == "pass", !is_over_limit);
    debug_assert!(admitted_increment <= 1);
    Ok(ResourceDecision {
        decision: decision.to_string(),
        consumed: admitted_increment,
        remaining,
        receipt_value,
    })
}

/// Round-robin over `(priority, budget class)` queues in key order, `quantum` tasks per turn, so
/// the order depends only on the tasks, never on OS timing.
pub fn deterministic_schedule(tasks: &[SchedulerTask], quantum: u64) -> Result<PackedValue> {
    ensure_within_bound(
        count_to_u64(tasks.len(), "scheduler tasks")?,
        BoundCap(MAX_RESOURCE_SEQUENCE_ITEMS_U64),
        "scheduler tasks",
    )?;
    let quantum_steps =
        bounded_positive_count(quantum, BoundCap(MAX_RESOURCE_SEQUENCE_ITEMS_U64), "scheduler quantum")?;
    let mut queues = alloc::collections::BTreeMap::<(u64, String), alloc::collections::VecDeque<&SchedulerTask>>::new();
    for task in tasks {
        validate_non_empty(&task.actor, FieldLabel("scheduler task actor"))?;
        validate_non_empty(&task.budget_class, FieldLabel("scheduler budget class"))?;
        queues.entry((task.priority, task.budget_class.clone())).or_default().push_back(task);
    }
    let mut order = Vec::with_capacity(tasks.len());
    while queues.values().any(|queue| !queue.is_empty()) {
        for queue in queues.values_mut() {
            let turn = queue.len().min(quantum_steps);
            for task in queue.drain(..turn) {
                check_sequence_addition(order.len(), "scheduler order")?;
                order.push(scheduled_value(task));
            }
        }
    }
    debug_assert_eq!(order.len(), tasks.len());
    debug_assert!(queues.values().all(alloc::collections::VecDeque::is_empty));
    Ok(record("resource-scheduler-v1", vec![
        string(molten_preserves_core::schema::RESOURCE_SCHEDULER_SCHEMA),
        record("policy", vec![string("deterministic-round-robin")]),
        record("order", vec![sequence(order)]),
        checks_value(&[("os-timing-independent", "pass"), ("deterministic-fairness", "pass")]),
    ]))
}

fn scheduled_value(task: &SchedulerTask) -> PackedValue {
    record("scheduled", vec![
        string(&task.actor),
        u64_value(task.priority),
        u64_value(task.sequence),
        string(&task.budget_class),
    ])
}

/// Admit an adapter's `requested` budget against its `budget_cap`.
pub fn adapter_budget_decision(input: AdapterBudgetInput<'_>) -> Result<ResourceDecision> {
    let AdapterBudgetInput {
        kind,
        requested,
        budget_cap,
        context,
    } = input;
    validate_resource_kind(kind)?;
    validate_non_empty(context, FieldLabel("adapter budget context"))?;
    let is_over_limit = requested > budget_cap;
    let consumed = if is_over_limit { 0 } else { requested };
    let decision = if is_over_limit { "deny" } else { "pass" };
    let receipt_value = resource_receipt_value(&ReceiptValueInput {
        operation: context,
        decision,
        grant_ref: context,
        kind,
        requested,
        consumed,
        remaining: budget_cap.saturating_sub(consumed),
        diagnostics: &[if is_over_limit {
            "adapter-budget-exceeded"
        } else {
            "adapter-budget-admitted"
        }],
        consumption_ref: None,
    });
    debug_assert_eq!(decision == "pass", !is_over_limit);
    debug_assert!(consumed <= budget_cap);
    Ok(ResourceDecision {
        decision: decision.to_string(),
        consumed,
        remaining: budget_cap.saturating_sub(consumed),
        receipt_value,
    })
}

/// Place job stages in order while slots remain: `place:<stage>:<slots>` consumes the stage's
/// slots, and a stage that does not fit is `defer:<stage>:<slots>`.
pub fn plan_job_stages(stages: &[(&str, u64)], available_slots: u64) -> Result<Vec<String>> {
    let stage_count = count_to_u64(stages.len(), "job stage placements")?;
    ensure_within_bound(stage_count, BoundCap(MAX_RESOURCE_SEQUENCE_ITEMS_U64), "job stage placements")?;
    let mut slots = available_slots;
    let mut plan = Vec::with_capacity(stages.len());
    for (stage, required) in stages {
        validate_non_empty(stage, FieldLabel("job stage"))?;
        let placement = match slots.checked_sub(*required) {
            Some(left) => {
                slots = left;
                format!("place:{stage}:{required}")
            }
            None => format!("defer:{stage}:{required}"),
        };
        check_sequence_addition(plan.len(), "job stage placements")?;
        plan.push(placement);
    }
    Ok(plan)
}
