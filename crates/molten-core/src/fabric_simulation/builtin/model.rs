use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReferenceServiceState {
    TransactionalKeyValue(TransactionalKeyValueState),
    ReplicatedLog(ReplicatedLogState),
    DistributedScheduler(DistributedSchedulerState),
}

impl ReferenceServiceState {
    pub const fn kind(&self) -> crate::fabric::ReferenceSystemKind {
        match self {
            Self::TransactionalKeyValue(_) => crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
            Self::ReplicatedLog(_) => crate::fabric::ReferenceSystemKind::ReplicatedLog,
            Self::DistributedScheduler(_) => crate::fabric::ReferenceSystemKind::DistributedScheduler,
        }
    }
}

mod stores {
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub struct TransactionalKeyValueState {
        pub version: u64,
        pub values: alloc::collections::BTreeMap<String, String>,
        pub recovered_version: Option<u64>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum TransactionalKeyValueOperation {
        Commit {
            expected_version: u64,
            writes: Vec<(String, String)>,
        },
        Recover {
            checkpoint_version: u64,
            checkpoint_values: alloc::collections::BTreeMap<String, String>,
        },
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ReplicatedLogEntry {
        pub sequence: u64,
        pub payload_ref: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ReplicatedLogState {
        pub next_sequence: u64,
        pub retained_from: u64,
        pub replicated_through: Option<u64>,
        pub entries: Vec<ReplicatedLogEntry>,
    }

    impl Default for ReplicatedLogState {
        fn default() -> Self {
            Self {
                next_sequence: super::INITIAL_LOG_OFFSET,
                retained_from: super::INITIAL_LOG_OFFSET,
                replicated_through: None,
                entries: Vec::new(),
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum ReplicatedLogOperation {
        Append {
            payload_ref: String,
        },
        ReplicateThrough {
            sequence: u64,
        },
        RetainFrom {
            sequence: u64,
        },
        Recover {
            entries: Vec<ReplicatedLogEntry>,
            replicated_through: Option<u64>,
        },
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReferenceJobPhase {
    Pending,
    Leased,
    Completed,
}

impl ReferenceJobPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Leased => "leased",
            Self::Completed => "completed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceJobState {
    pub phase: ReferenceJobPhase,
    pub lease_owner: Option<String>,
    pub lease_epoch: u64,
    pub authoritative_completion_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DistributedSchedulerState {
    pub jobs: alloc::collections::BTreeMap<String, ReferenceJobState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DistributedSchedulerOperation {
    Submit {
        job_id: String,
    },
    Lease {
        job_id: String,
        owner: String,
    },
    Complete {
        job_id: String,
        owner: String,
        completion_ref: String,
        assignment_token: String,
    },
    Failover {
        job_id: String,
        next_owner: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReferenceServiceOperation {
    TransactionalKeyValue(TransactionalKeyValueOperation),
    ReplicatedLog(ReplicatedLogOperation),
    DistributedScheduler(DistributedSchedulerOperation),
}

impl ReferenceServiceOperation {
    pub const fn kind(&self) -> crate::fabric::ReferenceSystemKind {
        match self {
            Self::TransactionalKeyValue(_) => crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
            Self::ReplicatedLog(_) => crate::fabric::ReferenceSystemKind::ReplicatedLog,
            Self::DistributedScheduler(_) => crate::fabric::ReferenceSystemKind::DistributedScheduler,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReferenceTransitionDecision {
    Applied,
    Conflict,
    Denied,
}

impl ReferenceTransitionDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Conflict => "conflict",
            Self::Denied => "denied",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceServiceTransition {
    pub next: ReferenceServiceState,
    pub decision: ReferenceTransitionDecision,
    pub required_ports: Vec<crate::fabric::FabricPortClass>,
    /// The invariant names the transition reports for itself. A report is
    /// never evidence: the independent protocol oracle decides every result.
    pub semantic_invariants: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceServiceIssue {
    ServiceKindMismatch {
        state: crate::fabric::ReferenceSystemKind,
        operation: crate::fabric::ReferenceSystemKind,
    },
    MalformedIdentifier {
        field: &'static str,
        value: String,
    },
    MalformedRef {
        field: &'static str,
        value: String,
    },
    DuplicateWriteKey(String),
    VersionOverflow,
    LogOffsetOverflow,
    LogOffsetGap {
        expected: u64,
        actual: u64,
    },
    UnknownLogOffset(u64),
    RetentionBeyondReplication {
        retained_from: u64,
        replicated_through: Option<u64>,
    },
    DuplicateJob(String),
    UnknownJob(String),
    InvalidJobPhase {
        job_id: String,
        expected: ReferenceJobPhase,
        actual: ReferenceJobPhase,
    },
    LeaseOwnerMismatch {
        job_id: String,
        expected: String,
        actual: String,
    },
    MissingLeaseOwner(String),
    LeaseEpochOverflow,
    StaleAssignmentToken {
        job_id: String,
        expected_epoch: u64,
    },
    DuplicateAuthoritativeCompletion(String),
}

pub use stores::*;
