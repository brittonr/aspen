//! Requests, transition results, scan pages, and recovery decisions.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppendRequest {
    pub adapter_id: String,
    pub namespace_id: String,
    pub generation: u64,
    pub expected_sequence: u64,
    pub value: Vec<u8>,
    pub value_ref: String,
    pub durability: DurabilityLevel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ValuePrecondition {
    Any,
    Missing,
    Version(u64),
    ValueRef(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum OrderedMutation {
    Put {
        key: Vec<u8>,
        value: Vec<u8>,
        value_ref: String,
        precondition: ValuePrecondition,
    },
    Delete {
        key: Vec<u8>,
        precondition: ValuePrecondition,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtomicBatchRequest {
    pub domain: AtomicityDomain,
    pub generation: u64,
    pub mutations: Vec<OrderedMutation>,
    pub durability: DurabilityLevel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotRequest {
    pub kind: SnapshotKind,
    pub generation: u64,
    pub snapshot_ref: String,
    pub content_ref: String,
    pub ordered_state_ref: String,
    pub covered_log_sequence: Option<u64>,
    pub durability: DurabilityLevel,
}

/// One truncation of the durable log records a snapshot covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoveredTruncationInput<'a> {
    pub generation: u64,
    pub snapshot_ref: &'a str,
    /// The first durable record kept; it must exist and lie no later than one past the coverage.
    pub retain_from_sequence: u64,
    pub authority_ref: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectTransactionCommand {
    Reserve {
        transaction_id: String,
        generation: u64,
        operation_ref: String,
        expires_at_tick: Option<u64>,
        profile: EffectTransactionProfile,
    },
    Commit {
        transaction_id: String,
        generation: u64,
    },
    Abort {
        transaction_id: String,
        generation: u64,
    },
    Expire {
        transaction_id: String,
        generation: u64,
        observed_tick: u64,
    },
    MarkUncertain {
        transaction_id: String,
        generation: u64,
    },
    Reconcile {
        transaction_id: String,
        generation: u64,
        committed: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableTransition {
    pub next: DurableState,
    pub outcome: MutationOutcome,
    pub operation: String,
    pub affected_items: u64,
    pub affected_bytes: u64,
    pub retry_safe: bool,
    pub reconciliation_required: bool,
}

mod queries {
    use super::*;
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct OrderedScanRequest {
        pub start_inclusive: Option<Vec<u8>>,
        pub end_exclusive: Option<Vec<u8>>,
        pub max_entries: u64,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct OrderedScanPage {
        pub entries: Vec<(Vec<u8>, VersionedValue)>,
        pub continuation: Option<Vec<u8>>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct LogScanPage {
        pub records: Vec<LogRecord>,
        pub continuation: Option<u64>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CheckpointRestorePlan {
        pub snapshot: SnapshotRecord,
        pub target_generation: u64,
        pub restored_state_ref: String,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum RecoveryDisposition {
        Admit,
        RepairRequired,
        QuarantineRequired,
        Deny,
    }

    impl RecoveryDisposition {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Admit => "admit",
                Self::RepairRequired => "repair-required",
                Self::QuarantineRequired => "quarantine-required",
                Self::Deny => "deny",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RecoveryInventory {
        pub active_generation: u64,
        pub expected_schema_ref: String,
        pub permit_repair: bool,
        pub permit_quarantine: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RecoveryDecision {
        pub disposition: RecoveryDisposition,
        pub diagnostics: Vec<DurabilityIssue>,
        pub durable_log_tail: Option<u64>,
        pub snapshot_count: u64,
        pub unresolved_effect_count: u64,
    }
}

pub use queries::*;
