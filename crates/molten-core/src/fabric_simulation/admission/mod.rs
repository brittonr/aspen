#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod content;
mod layout;

pub use content::*;
pub(crate) use layout::*;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldIssue {
    SchemaMismatch,
    MalformedRef {
        field: &'static str,
        value: String,
    },
    MalformedIdentifier {
        field: &'static str,
        value: String,
    },
    EmptyCollection(&'static str),
    TooManyItems {
        field: &'static str,
        actual: usize,
        maximum: usize,
    },
    DuplicateNode(String),
    DuplicatePortClass(crate::fabric::FabricPortClass),
    DuplicateWorkloadSequence(u64),
    DuplicateFault(String),
    DuplicateInvariant,
    ZeroGeneration(String),
    SameCoreMismatch {
        node_id: String,
        field: &'static str,
    },
    MissingPortClass(crate::fabric::FabricPortClass),
    NonDeterministicPort(crate::fabric::FabricPortClass),
    NodeRequiresMissingPort {
        node_id: String,
        class: crate::fabric::FabricPortClass,
    },
    WorkloadNodeUnknown(String),
    WorkloadServiceMismatch {
        node_id: String,
        expected: crate::fabric::ReferenceSystemKind,
        actual: crate::fabric::ReferenceSystemKind,
    },
    WorkloadSequenceGap {
        expected: u64,
        actual: u64,
    },
    FaultTargetUnknown(String),
    FaultBoundaryMissing(crate::fabric::FabricPortClass),
    FaultNotDeclared {
        class: crate::fabric::FabricPortClass,
        kind: SimulationFaultKind,
    },
    DirectExtensionStateMutation(String),
    ZeroFaultResourceCost(String),
    MissingUniversalInvariant(UniversalInvariantKind),
    MissingServiceInvariant(crate::fabric::ReferenceSystemKind),
    Unbounded(&'static str),
    StructuralBoundExceeded {
        field: &'static str,
        actual: u64,
        maximum: u64,
    },
    ClaimOverreach(SimulationClaimProfile),
    MissingNonClaim(SimulationNonClaim),
    DuplicateNonClaim,
    AmbientInput(String),
}

pub fn admit_simulated_world(manifest: &SimulatedWorldManifest) -> Result<AdmittedSimulatedWorld, Vec<WorldIssue>> {
    let mut issues = Vec::new();
    validate_world_identity(manifest, &mut issues);
    validate_bounds(manifest, &mut issues);
    validate_nodes(manifest, &mut issues);
    validate_ports(manifest, &mut issues);
    validate_workload(manifest, &mut issues);
    validate_faults(manifest, &mut issues);
    validate_invariants(manifest, &mut issues);
    validate_claims(manifest, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }

    let normalized = normalize_mechanisms(manifest);
    Ok(AdmittedSimulatedWorld {
        manifest: normalized,
        installed: None,
    })
}

pub(super) fn validate_installed_mechanisms(manifest: &SimulatedWorldManifest) -> Vec<WorldIssue> {
    let mut issues = Vec::new();
    validate_world_identity(manifest, &mut issues);
    validate_bounds(manifest, &mut issues);
    validate_nodes(manifest, &mut issues);
    validate_ports(manifest, &mut issues);
    validate_faults(manifest, &mut issues);
    validate_claims(manifest, &mut issues);
    validate_universal_invariants(manifest, &mut issues);
    let mut seen = alloc::collections::BTreeSet::new();
    issues.reserve(manifest.invariants.len());
    for invariant in &manifest.invariants {
        if !seen.insert(invariant_order(invariant)) {
            issues.push(WorldIssue::DuplicateInvariant);
        }
    }
    issues
}

// r[impl molten.fabric_simulation.installed_extension_reference_preservation]
pub(super) fn normalize_mechanisms(manifest: &SimulatedWorldManifest) -> SimulatedWorldManifest {
    let mut normalized = manifest.clone();
    normalized.nodes.sort_by(|left, right| left.node_id.cmp(&right.node_id));
    normalized.port_profiles.sort_by_key(|profile| profile.class);
    normalized.workload.sort_by_key(|step| step.sequence);
    normalized.faults.sort_by(|left, right| left.fault_id.cmp(&right.fault_id));
    normalized.invariants.sort_by_key(invariant_order);
    normalized.non_claims.sort();
    normalized
}
