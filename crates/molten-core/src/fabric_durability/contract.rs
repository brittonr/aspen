//! The durable-state profile, namespace contracts, and their validation.

mod validation;

pub use self::validation::validate_durable_profile;
pub use self::validation::validate_namespace_descriptor;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum DurabilityNonClaim {
    NoReplication,
    NoConsensus,
    NoDistributedTransaction,
    NoLinearizability,
    NoRemotePersistence,
    NoExtensionCorrectness,
    NoRecoveryCorrectness,
    NoDeletionAuthority,
}

impl DurabilityNonClaim {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoReplication => "does-not-prove-replication",
            Self::NoConsensus => "does-not-prove-consensus",
            Self::NoDistributedTransaction => "does-not-prove-distributed-transactions",
            Self::NoLinearizability => "does-not-prove-linearizability",
            Self::NoRemotePersistence => "does-not-prove-remote-persistence",
            Self::NoExtensionCorrectness => "does-not-prove-extension-correctness",
            Self::NoRecoveryCorrectness => "does-not-prove-recovery-correctness",
            Self::NoDeletionAuthority => "does-not-grant-deletion-authority",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum DurableAdapterKind {
    LiveRedb,
    DeterministicSimulation,
}

impl DurableAdapterKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LiveRedb => "live-redb",
            Self::DeterministicSimulation => "deterministic-simulation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum DurabilityLevel {
    Buffered,
    ProcessLoss,
    MachineLoss,
}

impl DurabilityLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Buffered => "buffered",
            Self::ProcessLoss => "process-loss",
            Self::MachineLoss => "machine-loss",
        }
    }

    pub const fn is_durable(self) -> bool {
        !matches!(self, Self::Buffered)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum MutationOutcome {
    Validated,
    Buffered,
    Durable,
    FailedBeforeMutation,
    FailedAfterPossibleMutation,
    CancelledBeforeMutation,
    CancelledAfterPossibleMutation,
    Uncertain,
    PreconditionFailed,
    DuplicateTerminal,
}

impl MutationOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Validated => "validated",
            Self::Buffered => "buffered",
            Self::Durable => "durable",
            Self::FailedBeforeMutation => "failed-before-mutation",
            Self::FailedAfterPossibleMutation => "failed-after-possible-mutation",
            Self::CancelledBeforeMutation => "cancelled-before-mutation",
            Self::CancelledAfterPossibleMutation => "cancelled-after-possible-mutation",
            Self::Uncertain => "uncertain",
            Self::PreconditionFailed => "precondition-failed",
            Self::DuplicateTerminal => "duplicate-terminal",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableStateProfile {
    pub schema: String,
    pub profile_id: String,
    pub profile_ref: String,
    pub adapter_kind: DurableAdapterKind,
    pub supported_levels: Vec<DurabilityLevel>,
    pub max_namespaces: u64,
    pub max_log_records: u64,
    pub max_ordered_entries: u64,
    pub max_operation_bytes: u64,
    pub max_namespace_bytes: u64,
    pub max_batch_operations: u64,
    pub max_snapshots: u64,
    pub max_effect_transactions: u64,
    pub non_claims: Vec<DurabilityNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtomicityDomain {
    pub domain_id: String,
    pub adapter_id: String,
    pub namespace_id: String,
    pub generation: u64,
    pub object_classes: Vec<DurableObjectClass>,
    pub max_operations: u64,
    pub max_bytes: u64,
    pub supported_levels: Vec<DurabilityLevel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum DurableObjectClass {
    LogRecord,
    OrderedValue,
    Snapshot,
    Checkpoint,
    EffectTransaction,
}

impl DurableObjectClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LogRecord => "log-record",
            Self::OrderedValue => "ordered-value",
            Self::Snapshot => "snapshot",
            Self::Checkpoint => "checkpoint",
            Self::EffectTransaction => "effect-transaction",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableNamespaceDescriptor {
    pub schema: String,
    pub profile_ref: String,
    pub adapter_id: String,
    pub namespace_id: String,
    pub generation: u64,
    pub value_schema_ref: String,
    pub atomicity_domain: AtomicityDomain,
    pub retention_authority_ref: Option<String>,
    pub quota_bytes: u64,
}
