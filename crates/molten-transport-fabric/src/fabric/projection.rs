use super::encode::*;
use super::*;

pub const FABRIC_BOUNDARY_SCHEMA: &str = "molten.fabric.boundary.v1";
pub const FABRIC_TIER_ADMISSION_SCHEMA: &str = "molten.fabric.tier-admission.v1";
pub const FABRIC_REFERENCE_MATRIX_SUITE_SCHEMA: &str = "molten.fabric.reference-matrix-suite.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalBoundary {
    pub report: FabricBoundaryReport,
    pub boundary_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalExtensionTierAdmission {
    pub admission: ExtensionTierAdmission,
    pub admission_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalPortBinding {
    pub binding: FabricPortBinding,
    pub descriptor_ref: String,
    pub registry_ref: String,
    pub binding_ref: String,
    pub descriptor_value: preserves::IOValue,
    pub registry_value: preserves::IOValue,
    pub binding_value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalEvidenceProfile {
    pub summary: FabricEvidenceProfileSummary,
    pub profile_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalReferenceMatrixSuite {
    pub summary: ReferenceMatrixSummary,
    pub suite_ref: String,
    pub value: preserves::IOValue,
}

// r[impl molten.fabric_boundary.fabric_identity]
// r[impl molten.fabric_boundary.mechanism_semantics_separation]
// r[impl molten.fabric_boundary.non_claims]
pub fn canonical_boundary(descriptor: &FabricBoundaryDescriptor) -> molten_node_host::error::Result<CanonicalBoundary> {
    let report = validate_fabric_boundary(descriptor).map_err(|issues| validation_error("fabric boundary", &issues))?;
    let value = boundary_value(&report);
    let boundary_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(CanonicalBoundary {
        report,
        boundary_ref,
        value,
    })
}

// r[impl molten.fabric_boundary.extension_tiers]
pub fn canonical_extension_tier_admission(
    request: &ExtensionTierRequest,
) -> molten_node_host::error::Result<CanonicalExtensionTierAdmission> {
    let admission = validate_extension_tier(request).map_err(|issues| validation_error("extension tier", &issues))?;
    let value = extension_tier_admission_value(&admission);
    let admission_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(CanonicalExtensionTierAdmission {
        admission,
        admission_ref,
        value,
    })
}

// r[impl molten.fabric_boundary.port_registry]
pub fn canonical_port_descriptor(
    descriptor: &FabricPortDescriptor,
) -> molten_node_host::error::Result<(String, preserves::IOValue)> {
    let registry = build_fabric_port_registry(std::slice::from_ref(descriptor))
        .map_err(|issues| validation_error("fabric port descriptor", &issues))?;
    let Some(normalized) = registry.descriptors().first() else {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "fabric port descriptor validation produced an empty registry",
        ));
    };
    let value = port_descriptor_value(normalized);
    let descriptor_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok((descriptor_ref, value))
}

// r[impl molten.fabric_boundary.port_registry]
pub fn resolve_canonical_port_binding(
    descriptors: &[FabricPortDescriptor],
    requirement: &FabricPortRequirement,
) -> molten_node_host::error::Result<CanonicalPortBinding> {
    let registry =
        build_fabric_port_registry(descriptors).map_err(|issues| validation_error("fabric port registry", &issues))?;
    let binding = resolve_fabric_port_binding(&registry, requirement)
        .map_err(|issues| validation_error("fabric port binding", &issues))?;
    let Some(descriptor) = registry.descriptors().iter().find(|descriptor| descriptor.key() == binding.key) else {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "fabric port binding resolved without its descriptor",
        ));
    };

    let descriptor_value = port_descriptor_value(descriptor);
    let descriptor_ref = molten_preserves_shell::canonical_hash(&descriptor_value)?;
    let registry_value = port_registry_value(&registry)?;
    let registry_ref = molten_preserves_shell::canonical_hash(&registry_value)?;
    let binding_value = fabric_port_binding_value(&binding, &descriptor_ref, &registry_ref);
    let binding_ref = molten_preserves_shell::canonical_hash(&binding_value)?;
    Ok(CanonicalPortBinding {
        binding,
        descriptor_ref,
        registry_ref,
        binding_ref,
        descriptor_value,
        registry_value,
        binding_value,
    })
}

// r[impl molten.fabric_boundary.evidence_granularity]
// r[impl molten.fabric_boundary.non_claims]
pub fn canonical_evidence_profile(
    profile: &FabricEvidenceProfile,
) -> molten_node_host::error::Result<CanonicalEvidenceProfile> {
    let summary = validate_fabric_evidence_profile(profile)
        .map_err(|issues| validation_error("fabric evidence profile", &issues))?;
    let value = evidence_profile_value(&summary);
    let profile_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(CanonicalEvidenceProfile {
        summary,
        profile_ref,
        value,
    })
}

// r[impl molten.fabric_boundary.reference_system_exit_criteria]
// r[impl molten.fabric_boundary.non_claims]
pub fn canonical_reference_matrix_suite(
    matrices: &[ReferenceSystemMatrix],
) -> molten_node_host::error::Result<CanonicalReferenceMatrixSuite> {
    let summary = validate_reference_system_matrices(matrices)
        .map_err(|issues| validation_error("fabric reference matrix", &issues))?;
    let value = reference_matrix_suite_value(&summary);
    let suite_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(CanonicalReferenceMatrixSuite {
        summary,
        suite_ref,
        value,
    })
}
