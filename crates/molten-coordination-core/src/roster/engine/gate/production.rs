//! The fail-closed production-admission decision: an exact policy-gated engine descriptor is
//! admitted for one declared environment only when that environment's policy and an operator
//! approval with matching refs, inside its validity window, are both present. Anything missing,
//! mismatched, or expired denies.

use molten_preserves_core::bounded::VecSink;

type Descriptor = super::types::ConsensusEngineDescriptor;
type Policy = super::types::ConsensusEngineProductionPolicy;
type Approval = super::types::ConsensusEngineOperatorApproval;
type Input<'a> = super::types::ConsensusEngineProductionAdmissionInput<'a>;
type Decision = super::types::ConsensusEngineProductionAdmissionDecision;

const DECISION_LABEL: &str = "consensus-engine-production-admission-decision-v1";

// r[impl molten.fabric_consistency.production_admission_decision]
pub fn decide_consensus_engine_production_admission(input: &Input<'_>) -> crate::roster::denial::Result<Decision> {
    let mut diagnostics = Vec::new();
    descriptor_diagnostics(input.descriptor, input.environment, &mut diagnostics);
    match input.policy {
        Some(policy) => policy_diagnostics(input.descriptor, input.environment, policy, &mut diagnostics),
        None => diagnostics.push(format!(
            "no environment-scoped production policy admits {} in environment {}",
            input.descriptor.implementation_id, input.environment
        )),
    }
    match (input.policy, input.approval) {
        (Some(policy), Some(approval)) => approval_diagnostics(input, policy, approval, &mut diagnostics),
        (None, Some(_)) => diagnostics.push("operator approval presented without its environment policy".to_owned()),
        (_, None) => diagnostics.push(format!(
            "no operator approval receipt admits {} in environment {}",
            input.descriptor.implementation_id, input.environment
        )),
    }
    crate::roster::screening::ensure_count_at_most(
        diagnostics.len(),
        crate::roster::MAX_RAFT_DIAGNOSTICS,
        "production admission diagnostics",
    )?;
    let decision = super::pass_or_deny(diagnostics.is_empty());
    let value = decision_value(input, decision, &diagnostics);
    Ok(Decision {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        descriptor_ref: input.descriptor.descriptor_ref.clone(),
        environment: input.environment.to_owned(),
        policy_ref: input.policy.map(|policy| policy.policy_ref.clone()),
        approval_ref: input.approval.map(|approval| approval.approval_ref.clone()),
        diagnostics,
        value,
    })
}

fn descriptor_diagnostics(descriptor: &Descriptor, environment: &str, diagnostics: &mut impl VecSink<String>) {
    let implementation = &descriptor.implementation_id;
    if !descriptor.enabled {
        diagnostics.push_item(format!("consensus engine {implementation} is disabled"));
    }
    if descriptor.production_admission_status != crate::roster::PRODUCTION_STATUS_POLICY_GATED {
        diagnostics.push_item(format!(
            "consensus engine {implementation} status {} cannot be production-admitted by policy",
            descriptor.production_admission_status
        ));
    }
    if environment.is_empty() || environment == super::CONSENSUS_ENVIRONMENT_MODEL {
        diagnostics.push_item(format!("production admission requires a declared environment, not {environment:?}"));
    }
}

fn policy_diagnostics(
    descriptor: &Descriptor,
    environment: &str,
    policy: &Policy,
    diagnostics: &mut impl VecSink<String>,
) {
    let is_exact_engine = policy.algorithm_profile == descriptor.profile_id
        && policy.profile_version == descriptor.profile_version
        && policy.implementation_id == descriptor.implementation_id;
    if !is_exact_engine {
        diagnostics.push_item(format!(
            "production policy {} names {}/{}/{}, not the exact engine {}/{}/{}",
            policy.policy_id,
            policy.algorithm_profile,
            policy.profile_version,
            policy.implementation_id,
            descriptor.profile_id,
            descriptor.profile_version,
            descriptor.implementation_id
        ));
    }
    if policy.environment != environment {
        diagnostics.push_item(format!(
            "production policy {} is scoped to environment {}, not {environment}",
            policy.policy_id, policy.environment
        ));
    }
    diagnostics.extend_items(
        super::PRODUCTION_EVIDENCE_CLASSES
            .iter()
            .filter(|class| !policy.evidence.contains_key(**class))
            .map(|class| format!("production policy {} binds no accepted {class} evidence", policy.policy_id)),
    );
    if !super::SUPPORTED_SWITCHOVER_ROLLBACK_POSTURES.contains(&policy.rollback_posture.as_str()) {
        diagnostics.push_item(format!("unsupported production rollback posture {}", policy.rollback_posture));
    }
}

fn approval_diagnostics(
    input: &Input<'_>,
    policy: &Policy,
    approval: &Approval,
    diagnostics: &mut impl VecSink<String>,
) {
    let mismatches = [
        (approval.policy_ref != policy.policy_ref, "environment policy"),
        (approval.descriptor_ref != input.descriptor.descriptor_ref, "exact engine descriptor"),
        (approval.environment != input.environment, "requested environment"),
        (approval.failure_model_ref != policy.failure_model_ref, "policy failure model"),
        (!approval_covers_policy_evidence(approval, policy), "policy evidence refs"),
    ];
    diagnostics.extend_items(
        mismatches
            .iter()
            .filter(|(is_mismatch, _)| *is_mismatch)
            .map(|(_, subject)| format!("operator approval {} does not match the {subject}", approval.approval_ref)),
    );
    if let Some(diagnostic) = approval_window_diagnostic(approval, policy, input.evaluated_at) {
        diagnostics.push_item(diagnostic);
    }
}

/// The approval names exactly the evidence refs the policy binds, no more and no fewer.
fn approval_covers_policy_evidence(approval: &Approval, policy: &Policy) -> bool {
    let bound = policy.evidence.values().collect::<alloc::collections::BTreeSet<_>>();
    let reviewed = approval.evidence_refs.iter().collect::<alloc::collections::BTreeSet<_>>();
    bound == reviewed
}

fn approval_window_diagnostic(approval: &Approval, policy: &Policy, evaluated_at: Option<u64>) -> Option<String> {
    let Some(now) = evaluated_at else {
        return Some("operator approval validity cannot be checked without an evaluation time".to_owned());
    };
    if approval.expires_at.saturating_sub(approval.approved_at) > policy.max_approval_seconds {
        return Some(format!(
            "operator approval window exceeds the policy bound of {} seconds",
            policy.max_approval_seconds
        ));
    }
    if now < approval.approved_at {
        return Some(format!("operator approval is not valid before {}", approval.approved_at));
    }
    if now >= approval.expires_at {
        return Some(format!("operator approval expired at {}", approval.expires_at));
    }
    None
}

fn decision_value(
    input: &Input<'_>,
    decision: &str,
    diagnostics: &[String],
) -> molten_preserves_core::model::PackedValue {
    let descriptor = input.descriptor;
    let has_policy = input.policy.is_some();
    let has_approval = input.approval.is_some();
    molten_preserves_core::build::record(DECISION_LABEL, vec![
        molten_preserves_core::build::string(super::CONSENSUS_ENGINE_PRODUCTION_DECISION_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("profile", vec![molten_preserves_core::build::string(
            &descriptor.profile_id,
        )]),
        molten_preserves_core::build::record("version", vec![molten_preserves_core::build::string(
            &descriptor.profile_version,
        )]),
        molten_preserves_core::build::record("implementation", vec![molten_preserves_core::build::string(
            &descriptor.implementation_id,
        )]),
        molten_preserves_core::build::record("descriptor", vec![molten_preserves_core::build::string(
            &descriptor.descriptor_ref,
        )]),
        molten_preserves_core::build::record("environment", vec![molten_preserves_core::build::string(
            input.environment,
        )]),
        molten_preserves_core::build::record("policy", vec![molten_preserves_core::build::optional_ref_value(
            input.policy.map(|policy| policy.policy_ref.as_str()),
        )]),
        molten_preserves_core::build::record("approval", vec![molten_preserves_core::build::optional_ref_value(
            input.approval.map(|approval| approval.approval_ref.as_str()),
        )]),
        molten_preserves_core::build::record("evaluated-at", vec![molten_preserves_core::build::sequence(
            input.evaluated_at.map(molten_preserves_core::build::u64_value).into_iter().collect(),
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("environment-policy", super::pass_or_deny(has_policy)),
            ("operator-approval", super::pass_or_deny(has_approval)),
            ("production-admission", decision),
        ]),
    ])
}
