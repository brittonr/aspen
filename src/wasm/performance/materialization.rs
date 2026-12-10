use super::model;
use super::profile;

mod bundle;
mod wizer;

pub use self::bundle::AdmittedPrecompiledComponent;
pub use self::bundle::Bundle;
pub use self::bundle::PERFORMANCE_MANTLE_BUNDLE_SCHEMA;
pub use self::bundle::PRECOMPILED_ADMISSION_SCHEMA;
pub use self::bundle::PrecompiledComponentManifest;
pub use self::bundle::PrecompiledRuntimeExpectation;
pub use self::bundle::WIZER_ADMISSION_SCHEMA;
pub use self::bundle::WizerVirtualImport;
pub use self::bundle::admit_precompiled_component;
pub use self::bundle::bundle_ref;
pub use self::bundle::verify;
pub use self::wizer::WizerTransformManifest;
pub use self::wizer::admit_wizer_artifact;
use self::wizer::validate_artifact_kind;
use self::wizer::validate_bundle_identity_fields;
use self::wizer::validate_ref_set;

const MAX_PERFORMANCE_EVIDENCE_REFS: usize = 128;
const MINIMUM_REPEATED_WIZER_OUTPUTS: usize = 2;
const REQUIRED_WIZER_NON_CLAIM: &str = "not-semantic-equivalence";
