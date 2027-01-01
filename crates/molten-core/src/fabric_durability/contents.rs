//! Durable namespace contents and the issues that deny a transition.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRecord {
    pub sequence: u64,
    pub value: Vec<u8>,
    pub value_ref: String,
    pub durability: DurabilityLevel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionedValue {
    pub value: Vec<u8>,
    pub value_ref: String,
    pub version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SnapshotKind {
    Snapshot,
    Checkpoint,
}

impl SnapshotKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Snapshot => "snapshot",
            Self::Checkpoint => "checkpoint",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotRecord {
    pub kind: SnapshotKind,
    pub snapshot_ref: String,
    pub content_ref: String,
    pub source_namespace: String,
    pub source_generation: u64,
    pub value_schema_ref: String,
    pub covered_log_sequence: Option<u64>,
    pub ordered_state_ref: String,
    pub durability: DurabilityLevel,
    pub corrupted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectTransactionPhase {
    Reserved,
    Committed,
    Aborted,
    Expired,
    Uncertain,
    ReconciledCommitted,
    ReconciledAborted,
}

impl EffectTransactionPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reserved => "reserved",
            Self::Committed => "committed",
            Self::Aborted => "aborted",
            Self::Expired => "expired",
            Self::Uncertain => "uncertain",
            Self::ReconciledCommitted => "reconciled-committed",
            Self::ReconciledAborted => "reconciled-aborted",
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Committed | Self::Aborted | Self::Expired | Self::ReconciledCommitted | Self::ReconciledAborted
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectTransactionProfile {
    pub durable_reservation: bool,
    pub exclusive: bool,
    pub expiring: bool,
    pub idempotent_commit: bool,
    pub compensating_abort: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectTransactionState {
    pub transaction_id: String,
    pub generation: u64,
    pub operation_ref: String,
    pub phase: EffectTransactionPhase,
    pub expires_at_tick: Option<u64>,
    pub profile: EffectTransactionProfile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableState {
    pub descriptor: DurableNamespaceDescriptor,
    pub buffered_log: Vec<LogRecord>,
    pub durable_log: Vec<LogRecord>,
    pub ordered: alloc::collections::BTreeMap<Vec<u8>, VersionedValue>,
    pub snapshots: alloc::collections::BTreeMap<String, SnapshotRecord>,
    pub effects: alloc::collections::BTreeMap<String, EffectTransactionState>,
    pub buffered_bytes: u64,
    pub durable_bytes: u64,
}

impl DurableState {
    pub fn empty(descriptor: DurableNamespaceDescriptor) -> Self {
        Self {
            descriptor,
            buffered_log: Vec::new(),
            durable_log: Vec::new(),
            ordered: alloc::collections::BTreeMap::new(),
            snapshots: alloc::collections::BTreeMap::new(),
            effects: alloc::collections::BTreeMap::new(),
            buffered_bytes: 0,
            durable_bytes: 0,
        }
    }

    pub fn next_log_sequence(&self) -> Result<u64, DurabilityIssue> {
        let last = self.buffered_log.last().or_else(|| self.durable_log.last()).map_or(0, |record| record.sequence);
        if self.buffered_log.is_empty() && self.durable_log.is_empty() {
            return Ok(0);
        }
        last.checked_add(1).ok_or(DurabilityIssue::SequenceOverflow)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DurabilityIssue {
    ProfileSchemaMismatch,
    NamespaceSchemaMismatch,
    EmptyField(&'static str),
    MalformedField(&'static str),
    MalformedContentRef(&'static str),
    ZeroLimit(&'static str),
    DuplicateValue(&'static str),
    MissingNonClaim(DurabilityNonClaim),
    UnsupportedDurability(DurabilityLevel),
    AdapterMismatch,
    NamespaceMismatch,
    AtomicityDomainMismatch,
    CrossAdapterBatch,
    CrossNamespaceBatch,
    GenerationMismatch { expected: u64, actual: u64 },
    StaleGeneration { active: u64, requested: u64 },
    EmptyValue,
    EmptyKey,
    KeyRangeInvalid,
    OperationLimitExceeded { actual: u64, maximum: u64 },
    ByteLimitExceeded { actual: u64, maximum: u64 },
    NamespaceQuotaExceeded { actual: u64, maximum: u64 },
    SequenceMismatch { expected: u64, actual: u64 },
    SequenceOverflow,
    VersionOverflow,
    PreconditionFailed,
    RetentionAuthorityRequired,
    SnapshotLimitExceeded,
    SnapshotNotFound,
    SnapshotCorrupt,
    SnapshotSchemaMismatch,
    EffectLimitExceeded,
    EffectNotFound,
    EffectAlreadyExists,
    EffectTerminal(EffectTransactionPhase),
    EffectNotExpired,
    EffectReconciliationRequired,
    LogGap { expected: u64, actual: u64 },
    UnresolvedEffect(String),
    CollectionLimitExceeded,
}
