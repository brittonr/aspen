//! The fail-closed production-admission decision: an exact policy-gated engine descriptor is
//! admitted for one declared environment only when that environment's committed policy is present
//! and the deciding node runs the startup source binding the policy names. Anything missing or
//! mismatched denies.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Descriptor = super::types::ConsensusEngineDescriptor;
type Policy = super::types::ConsensusEngineProductionPolicy;
type Input<'a> = super::types::ConsensusEngineProductionAdmissionInput<'a>;
type Decision = super::types::ConsensusEngineProductionAdmissionDecision;

const DECISION_LABEL: &str = "consensus-engine-production-admission-decision-v2";

// r[impl molten.fabric_consistency.production_admission_decision]
pub fn decide_consensus_engine_production_admission(input: &Input<'_>) -> crate::roster::denial::Result<Decision> {
    let mut diagnostics = descriptor_diagnostics(input.descriptor, input.environment);
    match input.policy {
        Some(policy) => {
            diagnostics.extend(policy_diagnostics(input.descriptor, input.environment, policy));
            diagnostics.extend(source_binding_diagnostic(policy, input.source_binding_ref));
        }
        None => diagnostics.push(format!(
            "no environment-scoped production policy admits {} in environment {}",
            input.descriptor.implementation_id, input.environment
        )),
    }
    crate::roster::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: diagnostics.len(),
            maximum: crate::roster::MAX_RAFT_DIAGNOSTICS,
        },
        "production admission diagnostics",
    )?;
    let decision = super::pass_or_deny(diagnostics.is_empty());
    let value = decision_value(input, decision, &diagnostics);
    debug_assert_eq!(diagnostics.is_empty(), decision == super::ENGINE_DECISION_PASS);
    debug_assert!(diagnostics.len() <= crate::roster::MAX_RAFT_DIAGNOSTICS);
    Ok(Decision {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        descriptor_ref: input.descriptor.descriptor_ref.clone(),
        environment: input.environment.to_owned(),
        policy_ref: input.policy.map(|policy| policy.policy_ref.clone()),
        source_binding_ref: input.source_binding_ref.map(str::to_owned),
        diagnostics,
        value,
    })
}

fn descriptor_diagnostics(descriptor: &Descriptor, environment: &str) -> Vec<String> {
    let implementation = &descriptor.implementation_id;
    let mut diagnostics = Vec::new();
    if !descriptor.enabled {
        diagnostics.push(format!("consensus engine {implementation} is disabled"));
    }
    if descriptor.production_admission_status != crate::roster::PRODUCTION_STATUS_POLICY_GATED {
        diagnostics.push(format!(
            "consensus engine {implementation} status {} cannot be production-admitted by policy",
            descriptor.production_admission_status
        ));
    }
    if environment.is_empty() || environment == super::CONSENSUS_ENVIRONMENT_MODEL {
        diagnostics.push(format!("production admission requires a declared environment, not {environment:?}"));
    }
    // r[impl molten.fabric_consistency.production_admission_decision]
    if environment == super::CONSENSUS_ENVIRONMENT_PRODUCTION {
        diagnostics.push(format!(
            "production admission is never decided for the reserved {environment:?} scope, only for a declared \
             environment"
        ));
    }
    debug_assert!(!implementation.is_empty());
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    diagnostics
}

fn policy_diagnostics(descriptor: &Descriptor, environment: &str, policy: &Policy) -> Vec<String> {
    let mut diagnostics = Vec::new();
    let is_exact_engine = policy.algorithm_profile == descriptor.profile_id
        && policy.profile_version == descriptor.profile_version
        && policy.implementation_id == descriptor.implementation_id;
    if !is_exact_engine {
        diagnostics.push(format!(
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
        diagnostics.push(format!(
            "production policy {} is scoped to environment {}, not {environment}",
            policy.policy_id, policy.environment
        ));
    }
    diagnostics.extend(
        super::PRODUCTION_EVIDENCE_CLASSES
            .iter()
            .filter(|class| !policy.evidence.contains_key(**class))
            .map(|class| format!("production policy {} binds no accepted {class} evidence", policy.policy_id)),
    );
    if !super::SUPPORTED_SWITCHOVER_ROLLBACK_POSTURES.contains(&policy.rollback_posture.as_str()) {
        diagnostics.push(format!("unsupported production rollback posture {}", policy.rollback_posture));
    }
    debug_assert!(!policy.policy_id.is_empty());
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    diagnostics
}

/// The policy admits only the runtime its evidence was gathered on: the deciding node's own
/// startup source binding must be exactly the one the policy names.
// r[impl molten.fabric_consistency.production_admission_source_binding]
fn source_binding_diagnostic(policy: &Policy, source_binding_ref: Option<&str>) -> Option<String> {
    match source_binding_ref {
        Some(running) if running == policy.source_binding_ref => None,
        Some(running) => Some(format!(
            "production policy {} admits startup source binding {}, not this node's {running}",
            policy.policy_id, policy.source_binding_ref
        )),
        None => Some(format!(
            "production policy {} admits startup source binding {}, and no startup source binding was presented",
            policy.policy_id, policy.source_binding_ref
        )),
    }
}

fn decision_value(
    input: &Input<'_>,
    decision: &str,
    diagnostics: &[String],
) -> molten_preserves_core::model::PackedValue {
    let descriptor = input.descriptor;
    let has_policy = input.policy.is_some();
    let is_bound_runtime = input
        .policy
        .zip(input.source_binding_ref)
        .is_some_and(|(policy, running)| policy.source_binding_ref == running);
    debug_assert!(!decision.is_empty());
    debug_assert!(!descriptor.descriptor_ref.is_empty());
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
        molten_preserves_core::build::record("source-binding", vec![molten_preserves_core::build::optional_ref_value(
            input.source_binding_ref,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("environment-policy", super::pass_or_deny(has_policy)),
            ("startup-source-binding", super::pass_or_deny(is_bound_runtime)),
            ("production-admission", decision),
        ]),
    ])
}
