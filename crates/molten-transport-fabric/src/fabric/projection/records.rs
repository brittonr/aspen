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
