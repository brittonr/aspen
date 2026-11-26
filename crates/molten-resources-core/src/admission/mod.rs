//! Admission chain for declarative resource records.
//!
//! Ordered admission phases for resource create, update, status, delete, and reconcile-apply
//! intents, plus status-subresource isolation. The shell owns persistence and side effects.

mod model;
mod status;

pub use model::AdmissionChainInput;
pub use model::AdmissionChainResult;
pub use model::AdmissionPhase;
pub use model::MutationEvidence;
pub use model::PhaseDecision;
pub use model::PhaseEvidence;
pub use model::PhaseResult;
pub use model::ResourceOperation;
pub use status::StatusOperationDecision;
pub use status::StatusOperationInput;
pub use status::validate_status_operation;
