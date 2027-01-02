//! Grant consumption, mailbox backpressure, assertion and adapter bounds, scheduling, and job
//! stage placement.

use super::*;

#[test]
fn grant_consumption_throttle_and_revocation_are_receipted() {
    let grant_value = sample_grant(KIND_EFFECT_CALLS, 2, None).expect("grant");
    let grant = parse_resource_grant(&grant_value).expect("parse grant");
    assert_eq!(grant.grant_ref, molten_preserves_core::build::canonical_hash(&grant_value));
    assert_eq!(
        consume(&grant_value, TestConsume {
            amount: 1,
            logical_time: 0,
            is_revoked: false
        })
        .decision,
        "pass"
    );
    let consumption = parse_consumption(&resource_consumption_value(&grant, ConsumptionValueInput {
        amount: 1,
        sequence_number: 0,
    }))
    .expect("parse consumption");
    let second = consume_resource(&ConsumeInput {
        grant_value: &grant_value,
        prior_consumptions: &[consumption],
        amount: 2,
        logical_time: 0,
        sequence: 1,
        is_revoked: false,
    })
    .expect("over consume");
    assert_eq!(second.decision, "throttle");
    assert_eq!(second.consumed, 0);
    assert_eq!(
        consume(&grant_value, TestConsume {
            amount: 1,
            logical_time: 0,
            is_revoked: true
        })
        .decision,
        "deny"
    );
}

#[test]
fn over_budget_throttles_even_when_revoked_and_names_the_first_blocker() {
    let grant_value = sample_grant(KIND_TURNS, 1, None).expect("grant");
    let decision = consume(&grant_value, TestConsume {
        amount: 2,
        logical_time: 0,
        is_revoked: true,
    });
    assert_eq!(decision.decision, "throttle");
    assert!(contains_string(&decision.receipt_value, "revoked"));
    assert!(!contains_string(&decision.receipt_value, "over-budget"));
}

#[test]
fn mailbox_overflow_is_deterministic_and_not_silent() {
    let first = ref_for("message-1");
    let second = ref_for("message-2");
    let accepted = apply_mailbox_backpressure(&[], &first, 1).expect("accepted");
    assert!(accepted.accepted);
    assert_eq!(accepted.queue, [first]);
    let denied = apply_mailbox_backpressure(&accepted.queue, &second, 1).expect("overflow");
    assert!(!denied.accepted);
    assert_eq!(denied.overflow, Some(second));
    assert!(contains_string(&denied.receipt_value, "mailbox-full"));
}

#[test]
fn turn_assertion_adapter_and_job_budgets_are_enforced() {
    let turn_grant = sample_grant(KIND_TURNS, 1, None).expect("turn grant");
    assert_eq!(
        consume(&turn_grant, TestConsume {
            amount: 1,
            logical_time: 0,
            is_revoked: false
        })
        .decision,
        "pass"
    );
    assert_eq!(
        consume(&turn_grant, TestConsume {
            amount: 2,
            logical_time: 0,
            is_revoked: false
        })
        .decision,
        "throttle"
    );
    assert_eq!(
        enforce_assertion_bound(AssertionBoundInput {
            current: 1,
            max_assertions: 1,
            assertion_ref: &ref_for("assertion"),
        })
        .expect("assertion")
        .decision,
        "deny"
    );
    assert_eq!(
        enforce_assertion_bound(AssertionBoundInput {
            current: 0,
            max_assertions: 1,
            assertion_ref: &ref_for("assertion"),
        })
        .expect("assertion")
        .decision,
        "pass"
    );
    assert_eq!(
        adapter_budget_decision(AdapterBudgetInput {
            kind: KIND_CPU_FUEL,
            requested: 10,
            budget_cap: 8,
            context: "wasmtime-fuel",
        })
        .expect("wasm")
        .decision,
        "deny"
    );
    assert_eq!(
        adapter_budget_decision(AdapterBudgetInput {
            kind: KIND_CPU_FUEL,
            requested: 4,
            budget_cap: 8,
            context: "steel-native-budget",
        })
        .expect("steel")
        .decision,
        "pass"
    );
    assert_eq!(
        adapter_budget_decision(AdapterBudgetInput {
            kind: KIND_BLOB_BYTES,
            requested: 9,
            budget_cap: 8,
            context: "blob-storage-network",
        })
        .expect("blob")
        .decision,
        "deny"
    );
    assert_eq!(plan_job_stages(&[("a", 1), ("b", 2)], 2).expect("plan"), vec!["place:a:1", "defer:b:2"]);
}

#[test]
fn unsupported_kinds_and_empty_stages_are_refused() {
    let unsupported = adapter_budget_decision(AdapterBudgetInput {
        kind: "gpu-seconds",
        requested: 1,
        budget_cap: 1,
        context: "adapter",
    })
    .expect_err("unsupported kind");
    assert_eq!(unsupported.to_string(), "unsupported resource kind gpu-seconds");
    let empty = plan_job_stages(&[(" ", 1)], 2).expect_err("empty stage");
    assert_eq!(empty.to_string(), "job stage must not be empty");
    let slots = apply_mailbox_backpressure(&[], &ref_for("message"), 4_097).expect_err("slot bound");
    assert_eq!(slots.to_string(), "mailbox slots count 4097 exceeds bound 4096");
}

#[test]
fn deterministic_scheduler_is_os_timing_independent() {
    let task = |actor: &str, sequence: u64| SchedulerTask {
        actor: actor.to_string(),
        priority: 0,
        sequence,
        budget_class: "normal".to_string(),
    };
    let tasks = [task("a", 1), task("b", 2), task("c", 3)];
    let first = deterministic_schedule(&tasks, 1).expect("schedule");
    assert_eq!(first, deterministic_schedule(&tasks, 1).expect("schedule"));
    assert!(contains_string(&first, "os-timing-independent"));
    assert_eq!(first, deterministic_schedule(&tasks, 0).expect("zero quantum runs one step"));
    let refused = deterministic_schedule(&tasks, 4_097).expect_err("quantum bound");
    assert_eq!(refused.to_string(), "scheduler quantum count 4097 exceeds bound 4096");
}

#[test]
fn expired_grant_denies_future_work_and_receipts_replay() {
    let grant_value = sample_grant(KIND_NETWORK_MESSAGES, 1, Some(5)).expect("grant");
    assert_eq!(
        consume(&grant_value, TestConsume {
            amount: 1,
            logical_time: 4,
            is_revoked: false
        })
        .decision,
        "pass"
    );
    let after = consume(&grant_value, TestConsume {
        amount: 1,
        logical_time: 5,
        is_revoked: false,
    });
    assert_eq!(after.decision, "deny");
    assert_eq!(
        after.receipt_value,
        consume(&grant_value, TestConsume {
            amount: 1,
            logical_time: 5,
            is_revoked: false
        })
        .receipt_value
    );
}
