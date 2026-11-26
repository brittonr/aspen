//! Predicate receipts keep the refs the shell computed before extraction.

use alloc::collections::BTreeSet;

use super::content;
use super::demo_value;
use super::goldens::golden;
use crate::dataspace::RuntimeState;
use crate::predicates::RecordPatternEntry;
use crate::predicates::RuntimePattern;
use crate::predicates::RuntimeServiceDependenciesState;
use crate::predicates::RuntimeVatRollbackCleanupState;
use crate::turn::RuntimeStep;

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn pattern_receipts_and_the_rendered_denial_diagnostic_keep_the_shell_refs() {
    let entry = RecordPatternEntry {
        position: 0,
        pattern: Box::new(RuntimePattern::wildcard("name")),
    };
    let cases = [
        ("exact", RuntimePattern::exact(demo_value("a"))),
        ("wildcard", RuntimePattern::wildcard("all")),
        ("record", RuntimePattern::record("demo", vec![entry])),
        ("bad", RuntimePattern::wildcard("")),
    ];
    for (label, pattern) in cases {
        let result = crate::predicates::evaluate_pattern_match(&pattern, &demo_value("a"));
        assert_eq!(result.receipt.receipt_ref, golden(&format!("pattern.{label}")), "pattern {label}");
    }
    let bad = crate::predicates::evaluate_pattern_match(&RuntimePattern::wildcard(""), &demo_value("a"));
    assert_eq!(bad.receipt.diagnostics, vec![golden("pattern.bad.diagnostics").to_string()]);
    assert!(!bad.is_match);
}

fn observed_state() -> RuntimeState {
    let mut state = RuntimeState::new(3);
    let steps = [
        RuntimeStep::Observe {
            actor: "observer".into(),
            pattern: demo_value("a"),
        },
        RuntimeStep::Assert {
            actor: "owner".into(),
            value: demo_value("a"),
        },
        RuntimeStep::Send {
            from: "owner".into(),
            to: "observer".into(),
            body: demo_value("b"),
        },
    ];
    for step in &steps {
        state.apply_step(step);
    }
    state
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn visibility_and_delivery_receipts_keep_the_shell_refs() {
    let snapshot = observed_state().snapshot();
    let owners: BTreeSet<String> = ["owner".to_string()].into_iter().collect();
    let visibility = crate::predicates::evaluate_assertion_visibility(&snapshot, &demo_value("a"), &owners);
    assert_eq!(visibility.receipt.receipt_ref, golden("visibility"));
    assert!(visibility.is_visible);
    let observer = snapshot.observers.iter().next().expect("observer").clone();
    let delivery = crate::predicates::evaluate_observe_initial_delivery(&snapshot, &observer).expect("delivery");
    assert_eq!(delivery.receipt.receipt_ref, golden("delivery"));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn service_and_rollback_cleanup_receipts_keep_the_shell_refs() {
    let dependencies = RuntimeServiceDependenciesState {
        service_ref: content("service"),
        demanded_service_refs: vec![content("service")],
        dependency_refs: vec![content("dependency")],
        ready_service_refs: vec![content("dependency")],
        failed_service_refs: Vec::new(),
        force_run_refs: Vec::new(),
        restart_refs: Vec::new(),
        reverse_dependency_refs: Vec::new(),
        shutdown_refs: Vec::new(),
        live_demand_demanders: vec!["demander".into()],
    };
    let result = crate::predicates::evaluate_service_dependencies(&dependencies);
    assert_eq!(result.receipt.receipt_ref, golden("dependencies"));
    let cleanup = RuntimeVatRollbackCleanupState {
        rollback_receipt_ref: content("rollback"),
        before_snapshot_ref: content("before"),
        final_snapshot_ref: content("before"),
        rolled_back_refs: vec![content("call")],
        remaining_assertion_refs: Vec::new(),
        remaining_observer_refs: Vec::new(),
        remaining_pending_call_refs: Vec::new(),
        remaining_authority_snapshot_refs: Vec::new(),
    };
    let result = crate::predicates::evaluate_vat_rollback_cleanup(&cleanup);
    assert_eq!(result.receipt.receipt_ref, golden("vat-cleanup"));
    assert!(result.is_allowed);
}
