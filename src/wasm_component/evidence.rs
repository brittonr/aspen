pub(crate) mod materialization;
pub(crate) mod receipt;

mod materialization_facade {
    pub use super::materialization::Admission;
    pub use super::materialization::AdmissionEnvelope;
    pub use super::materialization::ArtifactSource;
    pub use super::materialization::COMPONENT_ADMISSION_ENVELOPE_SCHEMA;
    pub use super::materialization::MANTLE_COMPONENT_BUNDLE_SCHEMA;
    pub use super::materialization::MantleBundle;
    pub use super::materialization::MaterializedObjectIdentity;
    pub use super::materialization::VerifiedBundle;
    pub use super::materialization::mantle_bundle_ref;
    pub use super::materialization::verify;
}

mod receipt_facade {
    pub use super::receipt::COMPONENT_RECEIPT_SCHEMA;
    pub use super::receipt::Decision;
    pub use super::receipt::ExecutionRecord;
    pub use super::receipt::Input;
    pub use super::receipt::Stage;
    pub use super::receipt::build;
    pub use super::receipt::replay_receipts_match;
    pub use super::receipt::summary;
    pub use super::receipt::validate;
    pub use super::receipt::validate_against;
    pub use super::receipt::validate_chain;
    pub use super::receipt::value;
}

pub use self::materialization_facade::*;
pub use self::receipt_facade::*;
