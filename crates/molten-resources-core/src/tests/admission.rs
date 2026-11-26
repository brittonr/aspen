//! Status-subresource isolation.

use crate::admission::StatusOperationInput;
use crate::admission::validate_status_operation;

fn status_only() -> StatusOperationInput {
    StatusOperationInput {
        current_generation: 1,
        proposed_generation: 1,
        changes_desired_ref: false,
        changes_desired_generation: false,
        changes_finalizers: false,
        changes_authority_metadata: false,
        has_status_condition_evidence: true,
    }
}

#[test]
fn valid_status_operation_isolates_status() {
    let decision = validate_status_operation(&status_only());
    assert!(decision.pass);
    assert!(decision.diagnostics.is_empty());
}

#[test]
fn status_operation_attempting_desired_mutation_denies() {
    let input = StatusOperationInput {
        proposed_generation: 2,
        changes_desired_ref: true,
        changes_desired_generation: true,
        ..status_only()
    };
    let decision = validate_status_operation(&input);
    assert!(!decision.pass);
    assert!(decision.diagnostics.iter().any(|d| d.contains("desired-state ref")));
    assert!(decision.diagnostics.iter().any(|d| d.contains("desired generation")));
}

#[test]
fn unchanged_generation_flag_without_advance_is_admitted() {
    let input = StatusOperationInput {
        changes_desired_generation: true,
        ..status_only()
    };
    assert!(validate_status_operation(&input).pass);
}

#[test]
fn status_operation_cannot_alter_finalizers_or_authority() {
    let input = StatusOperationInput {
        changes_finalizers: true,
        changes_authority_metadata: true,
        ..status_only()
    };
    let decision = validate_status_operation(&input);
    assert!(!decision.pass);
    assert_eq!(decision.diagnostics, [
        "status operation cannot alter finalizers",
        "status operation cannot alter authority-bearing metadata",
    ]);
}

#[test]
fn status_operation_must_have_condition_evidence() {
    let input = StatusOperationInput {
        has_status_condition_evidence: false,
        ..status_only()
    };
    let decision = validate_status_operation(&input);
    assert!(!decision.pass);
    assert!(decision.diagnostics.iter().any(|d| d.contains("condition evidence")));
}
