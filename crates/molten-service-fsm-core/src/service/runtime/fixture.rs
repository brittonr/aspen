//! The two-service fixture suite: a frontend that depends on a backend, with full startup
//! evidence, so a run starts the backend and then the frontend.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::codec::*;
use super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::*;

/// The synthetic `blake3:` ref of a fixture label.
pub(crate) fn synthetic_ref(label: &str) -> String {
    canonical_hash(&record("service-runtime-fixture-ref", vec![string(label)]))
}

/// The two-service fixture suite.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn two_unit_suite_value() -> Result<PackedValue> {
    let evidence = EvidenceInput {
        authority_refs: vec![synthetic_ref("service-authority")],
        policy_refs: vec![synthetic_ref("service-policy")],
        resource_refs: vec![synthetic_ref("service-resource")],
        effect_profile_refs: vec![synthetic_ref("service-effect")],
        source_gate_refs: vec![synthetic_ref("service-source-gate")],
        scheduler_ref: Some(synthetic_ref("service-scheduler")),
        effect_log_refs: vec![synthetic_ref("service-effect-log")],
    };
    let backend_manifest = manifest_of(&evidence, "backend", Vec::new())?;
    let frontend_manifest = manifest_of(&evidence, "frontend", vec!["svc:backend".to_string()])?;
    let backend_demand = demand_of(&evidence, "backend", &backend_manifest)?;
    let frontend_demand = demand_of(&evidence, "frontend", &frontend_manifest)?;
    debug_assert!(!evidence.authority_refs.is_empty());
    debug_assert_ne!(backend_manifest, frontend_manifest);
    suite_value(&SuiteInput {
        manifests: vec![backend_manifest, frontend_manifest],
        demands: vec![backend_demand, frontend_demand],
        statuses: Vec::new(),
        evidence,
    })
}

/// The manifest of `svc:<name>`, owned by the fixture authority.
fn manifest_of(evidence: &EvidenceInput, name: &str, dependencies: Vec<String>) -> Result<PackedValue> {
    unit_manifest_value(&UnitManifestInput {
        service_id: format!("svc:{name}"),
        owner_authority_ref: evidence.authority_refs[0].clone(),
        target_ref: synthetic_ref(&format!("{name}-target")),
        dependencies,
        provided_assertion_refs: vec![synthetic_ref(&format!("{name}-ready-pattern"))],
        restart_policy_ref: synthetic_ref(&format!("{name}-restart")),
        policy_refs: evidence.policy_refs.clone(),
        resource_refs: evidence.resource_refs.clone(),
        effect_profile_refs: evidence.effect_profile_refs.clone(),
    })
}

/// The operator's demand `demand:<name>` for `svc:<name>`, pinned to `manifest`.
fn demand_of(evidence: &EvidenceInput, name: &str, manifest: &PackedValue) -> Result<PackedValue> {
    unit_demand_value(&UnitDemandInput {
        demand_id: format!("demand:{name}"),
        service_id: format!("svc:{name}"),
        requester_ref: synthetic_ref("operator"),
        manifest_ref: Some(canonical_hash(manifest)),
        policy_refs: evidence.policy_refs.clone(),
    })
}
