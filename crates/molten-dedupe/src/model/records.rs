use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GapPolicy {
    Deny,
    Retry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationId {
    pub operation_ref: String,
    pub scope_ref: String,
    pub producer: String,
    pub consumer: String,
    pub sequence: u64,
    pub intent: String,
    pub payload_ref: String,
    pub policy_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub window_ref: String,
    pub scope_ref: String,
    pub scope_profile: String,
    pub next_sequence: u64,
    pub lowest_retained: u64,
    pub retention_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedupEntry {
    pub entry_ref: String,
    pub dedup_key: String,
    pub operation_ref: String,
    pub scope_ref: String,
    pub producer: String,
    pub consumer: String,
    pub sequence: u64,
    pub intent: String,
    pub payload_ref: String,
    pub semantic_result_ref: Option<String>,
    pub first_receipt_ref: String,
    pub evidence_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub receipt_ref: String,
    pub decision: String,
    pub operation_ref: String,
    pub scope_ref: String,
    pub window_ref: String,
    pub prior_receipt_ref: Option<String>,
    pub semantic_result_ref: Option<String>,
    pub side_effect: String,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub operation: OperationId,
    pub window: Window,
    pub receipt: Receipt,
    pub entry: Option<DedupEntry>,
    pub should_commit_side_effect: bool,
    pub prior_semantic_result_ref: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum IdempotencyDecisionKind {
    First,
    Duplicate,
    Conflict,
    Stale,
    Gap,
    Retry,
}

impl IdempotencyDecisionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Duplicate => "duplicate",
            Self::Conflict => "conflict",
            Self::Stale => "stale",
            Self::Gap => "gap",
            Self::Retry => "retry",
        }
    }

    pub fn should_commit_side_effect(self) -> bool {
        matches!(self, Self::First)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotencyDecisionLaw {
    pub kind: IdempotencyDecisionKind,
    pub prior_receipt_ref: Option<String>,
    pub prior_semantic_result_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub should_commit_side_effect: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct DecisionLawInput<'a> {
    pub operation: &'a OperationId,
    pub window: &'a Window,
    pub existing_entry: Option<&'a DedupEntry>,
    pub evidence_refs: &'a [String],
    pub gap_policy: GapPolicy,
}
