//! The ordered admission chain and status-subresource isolation.

use super::*;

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

fn evidence(label: &str) -> Option<PhaseEvidence> {
    Some(PhaseEvidence {
        evidence_refs: vec![ref_for(label)],
    })
}

fn mutation(label: &str) -> Option<MutationEvidence> {
    Some(MutationEvidence {
        rule_ref: ref_for(&format!("{label}-rule")),
        pre_mutation_ref: ref_for(&format!("{label}-pre")),
        post_mutation_ref: ref_for(&format!("{label}-post")),
    })
}

fn chain(operation: ResourceOperation) -> AdmissionChainInput {
    AdmissionChainInput {
        operation,
        resource_ref: ref_for("resource"),
        candidate_ref: ref_for("candidate"),
        envelope_decode_passed: evidence("env"),
        schema_validation_passed: evidence("schema"),
        authority_preflight_passed: evidence("authority"),
        defaulting_evidence: mutation("default"),
        mutation_evidence: mutation("mut"),
        final_validation_passed: evidence("final"),
        policy_evidence_gates: vec![ref_for("policy")],
    }
}

#[test]
fn admitted_resource_update_records_every_phase() {
    let result = evaluate_admission_chain(&chain(ResourceOperation::Update));
    assert!(result.pass, "admission chain should pass for valid input");
    assert_eq!(result.phase_results.len(), AdmissionPhase::all().len());
    let input = chain(ResourceOperation::Update);
    let plan = molten_preserves_core::build::record("resource-commit-plan-v1", vec![
        molten_preserves_core::build::string("admission-pass"),
        molten_preserves_core::build::string(&input.resource_ref),
        molten_preserves_core::build::string(&input.candidate_ref),
    ]);
    assert_eq!(result.commit_plan_ref, Some(molten_preserves_core::build::canonical_hash(&plan)));
}

#[test]
fn status_operation_defaulting_and_mutation_skipped() {
    let mut input = chain(ResourceOperation::Status);
    input.defaulting_evidence = None;
    input.mutation_evidence = None;
    let result = evaluate_admission_chain(&input);
    assert!(result.pass);
    assert_eq!(result.phase_results[3].decision, PhaseDecision::Skip);
    assert_eq!(result.phase_results[4].decision, PhaseDecision::Skip);
}

#[test]
fn missing_authority_preflight_denies_commit() {
    let mut input = chain(ResourceOperation::Update);
    input.authority_preflight_passed = None;
    let result = evaluate_admission_chain(&input);
    assert!(!result.pass, "missing authority preflight should deny");
    assert_eq!(result.commit_plan_ref, None);
    assert_eq!(result.phase_results[2].decision, PhaseDecision::Deny);
    assert!(result.phase_results[3..].iter().all(|phase| phase.decision == PhaseDecision::Skip));
    assert_eq!(result.diagnostics, ["phase authority-preflight denied: missing authority preflight evidence"]);
}

#[test]
fn missing_or_invalid_mutation_evidence_for_create_denies() {
    let mut input = chain(ResourceOperation::Create);
    input.mutation_evidence = None;
    assert!(!evaluate_admission_chain(&input).pass, "missing mutation evidence for create should deny");
    input.mutation_evidence = mutation("mut");
    if let Some(evidence) = input.mutation_evidence.as_mut() {
        evidence.post_mutation_ref = "not-a-ref".to_string();
    }
    let result = evaluate_admission_chain(&input);
    assert!(!result.pass);
    assert_eq!(result.phase_results[4].decision, PhaseDecision::Deny);
}
