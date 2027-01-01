//! Service demand admission over dependency readiness, and service lifecycle assertions.

use molten_dataspace_core::datum::*;
use molten_preserves_core::build::*;
use molten_preserves_core::schema::*;

use super::union::*;
use crate::denial::*;
use crate::phases::values::*;
use crate::phases::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const DEPENDENCY_DIAGNOSTIC_PREFIX: &str = "service dependency readiness missing";

/// One required dependency, its required assertion, and the assertions projected from that
/// dependency's committed state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceDependencyInput<'a> {
    pub dependency_ref: &'a str,
    pub requirement: ServiceRequirement,
    pub assertions: &'a ServiceAssertionSet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceDemandEvaluationInput<'a> {
    pub service_id: &'a str,
    pub demand_ref: &'a str,
    pub manifest_ref: &'a str,
    pub dependencies: &'a [ServiceDependencyInput<'a>],
    pub authority_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceDemandEvaluation {
    pub decision: String,
    pub lifecycle_kind: String,
    pub diagnostics: Vec<String>,
    pub start_side_effect_admitted: bool,
    pub readiness_assertion: Option<RuntimeValue>,
}

/// Admits a service start once every dependency satisfies its requirement and authority, resource
/// and lifecycle evidence are present; otherwise the demand waits without a start side effect.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn evaluate_service_demand(input: &ServiceDemandEvaluationInput<'_>) -> Result<ServiceDemandEvaluation> {
    validate_service_demand_input(input)?;
    let diagnostics = demand_diagnostics(input);
    let is_missing_dependencies =
        diagnostics.iter().any(|diagnostic| diagnostic.starts_with(DEPENDENCY_DIAGNOSTIC_PREFIX));
    let lifecycle_kind = match (diagnostics.is_empty(), is_missing_dependencies) {
        (true, _) => "start",
        (false, true) => "dependency-wait",
        (false, false) => "admission-wait",
    };
    let decision = if diagnostics.is_empty() { "pass" } else { "wait" };
    let readiness_assertion = if diagnostics.is_empty() {
        Some(service_lifecycle_assertion(
            input.service_id,
            ServiceAssertionKind::Ready,
            Some(input.manifest_ref),
            &service_readiness_evidence_refs(input)?,
        )?)
    } else {
        None
    };
    Ok(ServiceDemandEvaluation {
        decision: decision.to_owned(),
        lifecycle_kind: lifecycle_kind.to_owned(),
        diagnostics,
        start_side_effect_admitted: decision == "pass",
        readiness_assertion,
    })
}

fn demand_diagnostics(input: &ServiceDemandEvaluationInput<'_>) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(MAX_DIAGNOSTICS.min(4));
    for dependency in input
        .dependencies
        .iter()
        .filter(|dependency| !dependency.requirement.satisfied_by(dependency.assertions))
    {
        diagnostics.push(format!(
            "{DEPENDENCY_DIAGNOSTIC_PREFIX} {} for {}",
            dependency.dependency_ref,
            dependency.requirement.as_str()
        ));
    }
    let evidence = [
        (input.authority_refs, "service start requires authority evidence"),
        (input.resource_refs, "service start requires resource evidence"),
        (input.evidence_refs, "service start requires lifecycle evidence"),
    ];
    diagnostics.extend(
        evidence
            .into_iter()
            .filter(|(refs, _)| refs.is_empty())
            .map(|(_, diagnostic)| diagnostic.to_owned()),
    );
    diagnostics
}

/// The `lifecycle-service-assertion-v1` dataspace assertion of one service lifecycle fact.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn service_lifecycle_assertion(
    service_id: &str,
    kind: ServiceAssertionKind,
    target_ref: Option<&str>,
    evidence_refs: &[String],
) -> Result<RuntimeValue> {
    if service_id.trim().is_empty() {
        return Err(denial("service lifecycle assertion id must be non-empty"));
    }
    if let Some(reference) = target_ref {
        validate_content_ref(reference)?;
    }
    validate_refs("evidence", evidence_refs)?;
    Ok(RuntimeValue::new(record("lifecycle-service-assertion-v1", vec![
        string(LIFECYCLE_SERVICE_ASSERTION_SCHEMA),
        text_field("service", service_id),
        text_field("kind", kind.as_str()),
        record("target", vec![optional_ref_value(target_ref)]),
        refs_field("evidence", evidence_refs),
        lifecycle_checks(),
    ])))
}

fn validate_service_demand_input(input: &ServiceDemandEvaluationInput<'_>) -> Result<()> {
    if input.service_id.trim().is_empty() {
        return Err(denial("service demand id must be non-empty"));
    }
    validate_content_ref(input.demand_ref)?;
    validate_content_ref(input.manifest_ref)?;
    if input.dependencies.len() > MAX_REFS {
        return Err(denial("service dependency count exceeds the bound"));
    }
    for dependency in input.dependencies {
        validate_content_ref(dependency.dependency_ref)?;
    }
    validate_refs("authority", input.authority_refs)?;
    validate_refs("resource", input.resource_refs)?;
    validate_refs("evidence", input.evidence_refs)
}

fn service_readiness_evidence_refs(input: &ServiceDemandEvaluationInput<'_>) -> Result<Vec<String>> {
    let mut evidence_refs = Vec::with_capacity(
        input
            .evidence_refs
            .len()
            .saturating_add(input.dependencies.len())
            .saturating_add(SERVICE_READINESS_BASE_REF_COUNT),
    );
    evidence_refs.extend(input.evidence_refs.iter().cloned());
    evidence_refs.push(input.demand_ref.to_owned());
    evidence_refs.push(input.manifest_ref.to_owned());
    evidence_refs.extend(input.dependencies.iter().map(|dependency| dependency.dependency_ref.to_owned()));
    evidence_refs.sort();
    evidence_refs.dedup();
    validate_refs("service readiness evidence", &evidence_refs)?;
    Ok(evidence_refs)
}
