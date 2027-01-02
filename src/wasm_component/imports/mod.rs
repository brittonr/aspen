mod bookkeeping;
pub(crate) mod observation;
mod receipt;
pub(crate) mod surface;

mod receipt_facade {
    pub use super::observation::AdmissionRecord;
    pub use super::observation::ManifestSource;
    pub use super::observation::observe_artifact_surface;
    pub use super::observation::record_surface_admission;
    pub use super::receipt::ADMISSION_EVIDENCE_SCHEMA;
    pub use super::receipt::ADMISSION_NON_CLAIMS;
    pub use super::receipt::AdmissionEvidence;
    pub use super::receipt::AdmissionInput;
    pub use super::receipt::admission_evidence_value;
    pub use super::receipt::build_admission_evidence;
    pub use super::receipt::validate_admission_evidence;
    pub use super::receipt::validate_non_claims;
}

mod surface_facade {
    pub use super::observation::ArtifactSurfaceTarget;
    pub use super::surface::DeclaredManifest;
    pub use super::surface::DeclaredObservation;
    pub use super::surface::DeclaredVerdict;
    pub use super::surface::DeclaredWorld;
    pub use super::surface::MANIFEST_SCHEMA;
    pub use super::surface::ManifestInput;
    pub use super::surface::admit_declared;
    pub use super::surface::build_manifest;
    pub use super::surface::declared_world;
    pub use super::surface::facts_observation;
    pub use super::surface::manifest_value;
}

pub use self::receipt_facade::*;
pub use self::surface_facade::*;

/// Identity of the verifier that owns declared-surface admission.
pub const ADMISSION_VERIFIER: &str = "molten.wasm-import-admission/1";

/// Expected extraction tool identity pinned to the admitted wasmparser cohort.
pub fn expected_extraction_tool() -> String {
    format!("wasmparser/{}", super::profile::COMPONENT_WASMPARSER_VERSION)
}
