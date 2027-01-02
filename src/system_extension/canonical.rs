use super::*;

#[path = "canonical/manifest.rs"]
pub(crate) mod catalog;
pub(crate) mod events;
#[path = "canonical/readback.rs"]
pub(crate) mod inspect;
pub(crate) mod receipts;

mod catalog_exports {
    pub use super::catalog::AdmittedManifest;
    pub use super::catalog::CallbackExecutionDecision;
    pub use super::catalog::CallbackReceipt;
    pub use super::catalog::LifecycleReceipt;
    pub use super::catalog::admit_manifest;
    pub use super::inspect::OperatorStatusReadback;
    pub use super::inspect::parse_operator_status_readback;
}

mod receipt_exports {
    pub use super::receipts::EffectCompletion;
    pub use super::receipts::MigrationOperation;
    pub use super::receipts::OperatorStatus;
    pub use super::receipts::OperatorStatusRecord;
    pub use super::receipts::PortEffectOutput;
    pub use super::receipts::ServiceReadiness;
    pub use super::receipts::ServiceReadinessInput;
    pub use super::receipts::StateMigrationReceipt;
    pub use super::receipts::service_readiness;
}

pub use self::catalog_exports::*;
pub use self::receipt_exports::*;
