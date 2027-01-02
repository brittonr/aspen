//! The ordered admission chain: each phase passes, skips, or denies, and no phase after a denial
//! claims success.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Evaluate an ordered admission chain for a resource operation.
///
/// Returns an `AdmissionChainResult` with per-phase decisions. A later phase MUST NOT claim
/// success when an earlier phase denied: every phase after the first denial is skipped.
pub fn evaluate_admission_chain(input: &AdmissionChainInput) -> AdmissionChainResult {
    let phases = AdmissionPhase::all();
    let mut phase_results = Vec::with_capacity(phases.len());
    let mut denial_diagnostic = None;
    for phase in phases {
        let result = evaluate_single_phase(*phase, input);
        let is_denied = result.decision == PhaseDecision::Deny;
        if is_denied {
            denial_diagnostic = Some(format!("phase {} denied: {}", phase.as_str(), result.diagnostics.join(", ")));
        }
        phase_results.push(result);
        if is_denied {
            phase_results.extend(skipped_after(*phase));
            break;
        }
    }
    let is_overall_pass = denial_diagnostic.is_none();
    debug_assert_eq!(phase_results.len(), phases.len());
    debug_assert_eq!(is_overall_pass, denial_diagnostic.is_none());
    AdmissionChainResult {
        operation: input.operation,
        pass: is_overall_pass,
        phase_results,
        commit_plan_ref: is_overall_pass.then(|| commit_plan_ref(input)),
        diagnostics: denial_diagnostic.into_iter().collect(),
    }
}

/// Skip results for every phase after `denied`.
fn skipped_after(denied: AdmissionPhase) -> impl Iterator<Item = PhaseResult> {
    AdmissionPhase::all()
        .iter()
        .filter(move |remaining| remaining.index() > denied.index())
        .map(move |remaining| PhaseResult {
            phase: *remaining,
            decision: PhaseDecision::Skip,
            evidence_refs: Vec::new(),
            diagnostics: vec![format!("skipped because earlier phase {} denied", denied.as_str())],
        })
}

fn evaluate_single_phase(phase: AdmissionPhase, input: &AdmissionChainInput) -> PhaseResult {
    match phase {
        AdmissionPhase::EnvelopeDecode => {
            evidence_phase(phase, input.envelope_decode_passed.as_ref(), "missing envelope decode evidence")
        }
        AdmissionPhase::SchemaValidation => {
            evidence_phase(phase, input.schema_validation_passed.as_ref(), "missing schema validation evidence")
        }
        AdmissionPhase::AuthorityPreflight => {
            evidence_phase(phase, input.authority_preflight_passed.as_ref(), "missing authority preflight evidence")
        }
        AdmissionPhase::Defaulting => defaulting_result(phase, input),
        AdmissionPhase::ReviewedMutation => reviewed_mutation_result(phase, input),
        AdmissionPhase::FinalValidation => {
            evidence_phase(phase, input.final_validation_passed.as_ref(), "missing final validation evidence")
        }
        AdmissionPhase::PolicyEvidenceGates => policy_gates_result(phase, input),
        // Reaching the commit-plan phase means every earlier phase passed or skipped.
        AdmissionPhase::CommitPlan => passed_phase(phase, Vec::new()),
    }
}

/// Defaulting is skipped for status and delete operations, and when the resource has none.
fn defaulting_result(phase: AdmissionPhase, input: &AdmissionChainInput) -> PhaseResult {
    if matches!(input.operation, ResourceOperation::Status | ResourceOperation::Delete) {
        return unpassed_phase(
            phase,
            PhaseDecision::Skip,
            "defaulting skipped for status/delete operation".to_string(),
        );
    }
    match input.defaulting_evidence.as_ref() {
        Some(evidence) => passed_phase(phase, vec![evidence.rule_ref.clone()]),
        None => {
            unpassed_phase(phase, PhaseDecision::Skip, "no defaulting evidence (resource may have none)".to_string())
        }
    }
}

/// The policy evidence gates must have passed at least one gate.
fn policy_gates_result(phase: AdmissionPhase, input: &AdmissionChainInput) -> PhaseResult {
    if input.policy_evidence_gates.is_empty() {
        return unpassed_phase(phase, PhaseDecision::Deny, "no policy evidence gates passed".to_string());
    }
    passed_phase(phase, input.policy_evidence_gates.clone())
}

/// Mutation evidence is required for create and update operations, and the phase is skipped for
/// every other operation.
fn reviewed_mutation_result(phase: AdmissionPhase, input: &AdmissionChainInput) -> PhaseResult {
    if !matches!(input.operation, ResourceOperation::Create | ResourceOperation::Update) {
        let diagnostic = format!("mutation phase skipped for {:?} operation", input.operation);
        return unpassed_phase(phase, PhaseDecision::Skip, diagnostic);
    }
    let Some(evidence) = input.mutation_evidence.as_ref() else {
        let diagnostic = "missing mutation evidence for create/update operation".to_string();
        return unpassed_phase(phase, PhaseDecision::Deny, diagnostic);
    };
    let refs = [
        &evidence.rule_ref,
        &evidence.pre_mutation_ref,
        &evidence.post_mutation_ref,
    ];
    debug_assert!(matches!(input.operation, ResourceOperation::Create | ResourceOperation::Update));
    debug_assert_eq!(refs.len(), 3);
    if refs.iter().all(|reference| is_canonical_ref(reference)) {
        return passed_phase(phase, refs.into_iter().cloned().collect());
    }
    let diagnostic = "mutation evidence has invalid refs or pre/post mismatch".to_string();
    unpassed_phase(phase, PhaseDecision::Deny, diagnostic)
}

fn passed_phase(phase: AdmissionPhase, evidence_refs: Vec<String>) -> PhaseResult {
    PhaseResult {
        phase,
        decision: PhaseDecision::Pass,
        evidence_refs,
        diagnostics: Vec::new(),
    }
}

fn unpassed_phase(phase: AdmissionPhase, decision: PhaseDecision, diagnostic: String) -> PhaseResult {
    PhaseResult {
        phase,
        decision,
        evidence_refs: Vec::new(),
        diagnostics: vec![diagnostic],
    }
}

/// A pass carrying the phase's evidence refs, or a denial naming the missing evidence.
fn evidence_phase(phase: AdmissionPhase, evidence: Option<&PhaseEvidence>, missing: &str) -> PhaseResult {
    match evidence {
        Some(evidence) => passed_phase(phase, evidence.evidence_refs.clone()),
        None => unpassed_phase(phase, PhaseDecision::Deny, missing.to_string()),
    }
}

/// The commit plan ref: BLAKE3 over `<resource-commit-plan-v1 "admission-pass" resource
/// candidate>`.
fn commit_plan_ref(input: &AdmissionChainInput) -> String {
    canonical_hash(&record("resource-commit-plan-v1", vec![
        string("admission-pass"),
        string(&input.resource_ref),
        string(&input.candidate_ref),
    ]))
}
