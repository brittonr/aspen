#[path = "materialization/bundle.rs"]
mod pack;
#[path = "materialization/wizer.rs"]
mod preinit;

mod pack_facade {
    pub use super::pack::AdmittedPrecompiledComponent;
    pub use super::pack::Bundle;
    pub use super::pack::PERFORMANCE_MANTLE_BUNDLE_SCHEMA;
    pub use super::pack::PRECOMPILED_ADMISSION_SCHEMA;
    pub use super::pack::PrecompiledComponentManifest;
    pub use super::pack::PrecompiledRuntimeExpectation;
    pub use super::pack::WIZER_ADMISSION_SCHEMA;
    pub use super::pack::WizerVirtualImport;
    pub use super::pack::admit_precompiled_component;
    pub use super::pack::bundle_ref;
    pub use super::pack::verify;
}

mod preinit_facade {
    pub use super::preinit::WizerTransformManifest;
    pub use super::preinit::admit_wizer_artifact;
}

pub use self::pack_facade::*;
pub use self::preinit_facade::*;

const MAX_PERFORMANCE_EVIDENCE_REFS: usize = 128;
const MINIMUM_REPEATED_WIZER_OUTPUTS: usize = 2;
const REQUIRED_WIZER_NON_CLAIM: &str = "not-semantic-equivalence";
