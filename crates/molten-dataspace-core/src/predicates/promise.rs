//! Promise states, pipeline queues and promise uses.

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::refs_sequence;
use molten_preserves_core::build::sequence;
use molten_preserves_core::build::string;
use molten_preserves_core::build::u64_value;
use molten_preserves_core::model::PackedValue;

use super::RuntimePromiseStatus;
use super::RuntimePromiseUseKind;
use super::receipt::RuntimePredicateReceipt;
use super::receipt::optional_ref_record;
use super::receipt::optional_string_value;
use super::receipt::ref_record;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePromiseState {
    pub promise_id: String,
    pub status: RuntimePromiseStatus,
    pub value_ref: Option<String>,
    pub reason: Option<String>,
    pub caused_by: Vec<String>,
}

impl RuntimePromiseState {
    fn with_status(promise_id: impl Into<String>, status: RuntimePromiseStatus) -> Self {
        Self {
            promise_id: promise_id.into(),
            status,
            value_ref: None,
            reason: None,
            caused_by: Vec::new(),
        }
    }

    pub fn pending(promise_id: impl Into<String>) -> Self {
        Self::with_status(promise_id, RuntimePromiseStatus::Pending)
    }

    pub fn resolved(promise_id: impl Into<String>, value_ref: impl Into<String>) -> Self {
        Self {
            value_ref: Some(value_ref.into()),
            ..Self::with_status(promise_id, RuntimePromiseStatus::Resolved)
        }
    }

    pub fn broken(promise_id: impl Into<String>, reason: impl Into<String>, caused_by: Vec<String>) -> Self {
        Self {
            reason: Some(reason.into()),
            caused_by,
            ..Self::with_status(promise_id, RuntimePromiseStatus::Broken)
        }
    }

    pub fn cancelled(promise_id: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            reason: Some(reason.into()),
            ..Self::with_status(promise_id, RuntimePromiseStatus::Cancelled)
        }
    }

    pub fn timed_out(promise_id: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            reason: Some(reason.into()),
            ..Self::with_status(promise_id, RuntimePromiseStatus::TimedOut)
        }
    }

    pub fn promise_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    pub(crate) fn to_value(&self) -> PackedValue {
        record("runtime-promise-state-v1", vec![
            string(&self.promise_id),
            string(self.status.as_str()),
            optional_string_value(self.value_ref.as_deref()),
            optional_string_value(self.reason.as_deref()),
            refs_sequence(&self.caused_by),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromiseStateResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePromisePipelineEntry {
    pub sequence: u64,
    pub target_ref: String,
    pub operation: String,
}

impl RuntimePromisePipelineEntry {
    pub fn new(sequence: u64, target_ref: impl Into<String>, operation: impl Into<String>) -> Self {
        Self {
            sequence,
            target_ref: target_ref.into(),
            operation: operation.into(),
        }
    }

    fn to_value(&self) -> PackedValue {
        record("runtime-promise-pipeline-entry-v1", vec![
            u64_value(self.sequence),
            ref_record("target-ref", &self.target_ref),
            string(&self.operation),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePromisePipelineState {
    pub source: RuntimePromiseState,
    pub max_queue: u64,
    pub entries: Vec<RuntimePromisePipelineEntry>,
}

impl RuntimePromisePipelineState {
    pub fn new(source: RuntimePromiseState, max_queue: u64, entries: Vec<RuntimePromisePipelineEntry>) -> Self {
        Self {
            source,
            max_queue,
            entries,
        }
    }

    pub fn pipeline_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    pub(crate) fn to_value(&self) -> PackedValue {
        record("runtime-promise-pipeline-state-v1", vec![
            self.source.to_value(),
            u64_value(self.max_queue),
            sequence(self.entries.iter().map(RuntimePromisePipelineEntry::to_value).collect()),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromisePipelineResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePromiseUseState {
    pub source: RuntimePromiseState,
    pub use_kind: RuntimePromiseUseKind,
    pub dependent_call_ref: String,
    pub admitted_resolution_ref: Option<String>,
    pub admitted_pipeline_ref: Option<String>,
}

impl RuntimePromiseUseState {
    pub fn use_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    pub(crate) fn to_value(&self) -> PackedValue {
        record("runtime-promise-use-state-v1", vec![
            self.source.to_value(),
            string(self.use_kind.as_str()),
            ref_record("dependent-call-ref", &self.dependent_call_ref),
            optional_ref_record("admitted-resolution-ref", self.admitted_resolution_ref.as_deref()),
            optional_ref_record("admitted-pipeline-ref", self.admitted_pipeline_ref.as_deref()),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromiseUseResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}
