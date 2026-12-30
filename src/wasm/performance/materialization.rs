#[path = "materialization/bundle.rs"]
mod pack;
#[path = "materialization/wizer.rs"]
mod preinit;

pub use self::pack::AdmittedPrecompiledComponent;
pub use self::pack::Bundle;
pub use self::pack::PERFORMANCE_MANTLE_BUNDLE_SCHEMA;
pub use self::pack::PRECOMPILED_ADMISSION_SCHEMA;
pub use self::pack::PrecompiledComponentManifest;
pub use self::pack::PrecompiledRuntimeExpectation;
pub use self::pack::WIZER_ADMISSION_SCHEMA;
pub use self::pack::WizerVirtualImport;
pub use self::pack::admit_precompiled_component;
pub use self::pack::bundle_ref;
pub use self::pack::verify;
pub use self::preinit::WizerTransformManifest;
pub use self::preinit::admit_wizer_artifact;

const MAX_PERFORMANCE_EVIDENCE_REFS: usize = 128;
const MINIMUM_REPEATED_WIZER_OUTPUTS: usize = 2;
const REQUIRED_WIZER_NON_CLAIM: &str = "not-semantic-equivalence";
