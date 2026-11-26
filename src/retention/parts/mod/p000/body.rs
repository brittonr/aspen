use crate::bounded::VecSink;

type OrderedSet<T> = std::collections::BTreeSet<T>;
type CompoundClass = preserves::CompoundClass;
type IoValue = preserves::IOValue;
type LocalStorePath = crate::local_store::Locator;
type MoltenError = crate::error::Failure;
type Path = std::path::Path;
type Result<T> = crate::error::Result<T>;
type Value<T> = preserves::Value<T>;
type ValueClass = preserves::ValueClass;

pub use molten_retention_core::vocab::ACTION_COMPACT;
pub use molten_retention_core::vocab::ACTION_DELETE;
pub use molten_retention_core::vocab::ACTION_ELIGIBILITY;
pub use molten_retention_core::vocab::ACTION_PIN;
pub use molten_retention_core::vocab::ACTION_REDACT;
pub use molten_retention_core::vocab::ACTION_RETAIN;
pub use molten_retention_core::vocab::ACTION_TOMBSTONE;
pub use molten_retention_core::vocab::ACTION_UNPIN;
pub use molten_retention_core::vocab::ADMISSION_KIND_AUTHORITY;
pub use molten_retention_core::vocab::ADMISSION_KIND_POLICY;
pub use molten_retention_core::vocab::ADMISSION_KIND_REFERENCE_INDEX;
pub use molten_retention_core::vocab::ADMISSION_KIND_REMOTE_GC;
pub use molten_retention_core::vocab::ADMISSION_KIND_SUPPORTING_EVIDENCE;
pub use molten_retention_core::vocab::CLASS_AUDIT_RECEIPT;
pub use molten_retention_core::vocab::CLASS_DEBUG_TRACE;
pub use molten_retention_core::vocab::CLASS_DURABLE_VALUE;
pub use molten_retention_core::vocab::CLASS_EPHEMERAL_CACHE;
pub use molten_retention_core::vocab::CLASS_LEGAL_HOLD;
pub use molten_retention_core::vocab::CLASS_PRIVATE_SECRET_REF;
pub use molten_retention_core::vocab::CLASS_PUBLIC_ARTIFACT;
pub use molten_retention_core::vocab::CLASS_REPLAY_SNAPSHOT;
pub use molten_retention_core::vocab::CLASS_UPGRADE_ROLLBACK;
pub use molten_retention_core::vocab::SOURCE_ACTIVE_SESSION;
pub use molten_retention_core::vocab::SOURCE_ARTIFACT;
pub use molten_retention_core::vocab::SOURCE_BLOB;
pub use molten_retention_core::vocab::SOURCE_DOC;
pub use molten_retention_core::vocab::SOURCE_EVALUATION_CACHE;
pub use molten_retention_core::vocab::SOURCE_LEGAL_HOLD;
pub use molten_retention_core::vocab::SOURCE_OPERATOR_HOLD;
pub use molten_retention_core::vocab::SOURCE_POLICY;
pub use molten_retention_core::vocab::SOURCE_RECEIPT;
pub use molten_retention_core::vocab::SOURCE_REMOTE_CACHE;
pub use molten_retention_core::vocab::SOURCE_SECRET_REDACTION;
pub use molten_retention_core::vocab::SOURCE_SNAPSHOT;
pub use molten_retention_core::vocab::SOURCE_STORAGE_REF;
pub use molten_retention_core::vocab::SOURCE_TRANSCRIPT;
pub use molten_retention_core::vocab::SOURCE_UPGRADE;
use molten_retention_core::vocab::ADMISSION_KINDS;
use molten_retention_core::vocab::ACTIONS as RETENTION_ACTIONS;
use molten_retention_core::vocab::CLASSES as RETENTION_CLASSES;
use molten_retention_core::vocab::MAX_DIAGNOSTICS as MAX_RETENTION_DIAGNOSTICS;
use molten_retention_core::vocab::MAX_REFS as MAX_RETENTION_REFS;
use molten_retention_core::vocab::MAX_TEXT_LEN as MAX_RETENTION_TEXT_LEN;
use molten_retention_core::vocab::PIN_SOURCES;
use molten_retention_core::vocab::is_destructive_action;
use molten_retention_core::vocab::pass_or_deny;

const STORE_DIR: &str = "retention";
const PIN_DIR: &str = "pins";
const ADMISSION_DIR: &str = "admissions";
const REMOTE_CLEARANCE_DIR: &str = "remote-clearances";
const REMOTE_CLEARANCE_REQUEST_DIR: &str = "remote-clearance-requests";
const REMOTE_CLEARANCE_RESPONSE_DIR: &str = "remote-clearance-responses";
const REMOTE_CLEARANCE_IMPORT_DIR: &str = "remote-clearance-imports";
const REMOTE_CLEARANCE_LIVE_WORKFLOW_DIR: &str = "remote-clearance-live-workflows";
const GC_PLAN_DIR: &str = "gc-plans";
const GC_APPLY_DIR: &str = "gc-applies";
const GC_EXECUTE_DIR: &str = "gc-executes";
const GC_AUDIT_DIR: &str = "gc-audits";
const RECEIPT_DIR: &str = "receipts";
const TOMBSTONE_DIR: &str = "tombstones";
const BUNDLE_PROFILE_FILE: &str = "bundle-profile.preserves";
const BUNDLE_REDACTED_DIR: &str = "redacted";
const RETENTION_GC_LIFECYCLE_DIAGNOSTIC_CAPACITY: usize = 16;

type CapabilityBundleRoot = crate::local_store::ArtifactStoreRoot;
pub type CapabilityRetentionRoot = crate::local_store::RetentionStoreRoot;

pub fn open_capability_retention_root(root: &Path) -> Result<CapabilityRetentionRoot> {
    crate::local_store::RetentionStoreRoot::open(root)
}
const APPLY_DIAGNOSTICS: &str = "retention GC apply diagnostics";
const MAX_REF_FILE_NAME: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassProfileInput {
    pub class_name: String,
    pub minimum_age_seconds: u64,
    pub maximum_age_seconds: Option<u64>,
    pub deletion_authority_ref: String,
    pub policy_refs: Vec<String>,
    pub has_secret_redaction_hook: bool,
    pub has_remote_gc_plan: bool,
    pub can_compact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassProfile {
    pub profile_ref: String,
    pub class_name: String,
    pub minimum_age_seconds: u64,
    pub maximum_age_seconds: Option<u64>,
    pub deletion_authority_ref: String,
    pub policy_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinInput {
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub source: String,
    pub reason: String,
    pub owner_ref: String,
    pub expiry_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub has_authority: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub pin_ref: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub source: String,
    pub reason: String,
    pub owner_ref: String,
    pub expiry_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceIndexInput {
    pub object_ref: String,
    pub object_kind: String,
    pub pin_refs: Vec<String>,
    pub retained_refs: Vec<String>,
    pub tombstone_refs: Vec<String>,
    pub remote_refs: Vec<String>,
    pub is_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceIndex {
    pub index_ref: String,
    pub object_ref: String,
    pub object_kind: String,
    pub pin_refs: Vec<String>,
    pub retained_refs: Vec<String>,
    pub tombstone_refs: Vec<String>,
    pub remote_refs: Vec<String>,
    pub is_complete: bool,
    pub value: IoValue,
}

#[derive(Debug, Clone, Copy)]
pub struct UnpinObjectInput<'a, Root: ?Sized = Path> {
    pub root: &'a Root,
    pub pin_ref: &'a str,
    pub requester_ref: &'a str,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub has_authority: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct ReferenceIndexForObjectInput<'a, Root: ?Sized = Path> {
    pub root: &'a Root,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retained_refs: &'a [String],
    pub remote_refs: &'a [String],
    pub is_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationInput<'a, Root: ?Sized = Path> {
    pub root: &'a Root,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub requester_ref: &'a str,
    pub is_reference_index_complete: bool,
    pub retained_refs: &'a [String],
    pub remote_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub has_delete_authority: bool,
    pub has_remote_gc_clearance: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DestructiveEvidence {
    pub requester_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub retained_refs: Vec<String>,
    pub remote_peer_refs: Vec<String>,
    pub remote_refs: Vec<String>,
    pub reference_index_refs: Vec<String>,
    pub remote_gc_refs: Vec<String>,
    pub remote_clearance_refs: Vec<String>,
    pub is_reference_index_complete: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct GcPlanInput<'a, Root: ?Sized = Path> {
    pub root: &'a Root,
    pub subsystem: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub evidence: &'a DestructiveEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanGate {
    pub name: String,
    pub decision: String,
    pub required_refs: Vec<String>,
    pub admitted_refs: Vec<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcPlan {
    pub plan_ref: String,
    pub decision: String,
    pub subsystem: String,
    pub action: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub requester_ref: Option<String>,
    pub index_ref: String,
    pub evidence: DestructiveEvidence,
    pub gates: Vec<PlanGate>,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, Copy)]
pub struct GcApplyFromPlanInput<'a, Root: ?Sized = Path> {
    pub root: &'a Root,
    pub plan_ref: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcApply {
    pub apply_ref: String,
    pub decision: String,
    pub subsystem: String,
    pub action: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub requester_ref: Option<String>,
    pub plan_ref: String,
    pub recomputed_plan_ref: String,
    pub retention_receipt_ref: Option<String>,
    pub tombstone_ref: Option<String>,
    pub admission_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}
