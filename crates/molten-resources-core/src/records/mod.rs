//! Declarative resource records — canonical identity, metadata, status conditions, owner refs,
//! finalizers, and deletion gates.

mod deletion;
mod model;
mod validate;

pub use deletion::evaluate_deletion_gate;
pub use model::ConditionSeverity;
pub use model::ConditionStatus;
pub use model::DeletionDecision;
pub use model::DeletionGateInput;
pub use model::OwnerRef;
pub use model::ResourceMetadata;
pub use model::ResourceRecord;
pub use model::StatusCondition;
pub use validate::validate_metadata;
pub use validate::validate_resource_record;
pub use validate::validate_scoped_name;
pub use validate::validate_status_condition;

pub const MAX_LABEL_COUNT: usize = 256;
pub const MAX_ANNOTATION_COUNT: usize = 1024;
pub const MAX_LABEL_KEY_LENGTH: usize = 256;
pub const MAX_LABEL_VALUE_LENGTH: usize = 1024;
pub const MAX_ANNOTATION_KEY_LENGTH: usize = 512;
pub const MAX_ANNOTATION_VALUE_LENGTH: usize = 4096;
pub const MAX_SCOPED_NAME_LENGTH: usize = 512;
pub const MAX_OWNER_REFS: usize = 64;
pub const MAX_FINALIZERS: usize = 64;
pub const MAX_EVIDENCE_REFS: usize = 256;
/// Every caller-supplied deletion-gate fact is bounded like an annotation value.
pub const MAX_DELETION_FACT_BYTES: usize = MAX_ANNOTATION_VALUE_LENGTH;
const _: () = assert!(MAX_LABEL_COUNT > 0);
const _: () = assert!(MAX_ANNOTATION_COUNT > 0);
const _: () = assert!(MAX_OWNER_REFS > 0);
const _: () = assert!(MAX_FINALIZERS > 0);
