//! Command, execution-mode, and state-entry types for
//! [`super::ReplicatedCoordinationBackend`] and [`super::LocalOnlyCoordinationBackend`].
// r[impl molten.coordination.replicated_raft_backend]

/// Execution mode distinguishing live replicated Raft coordination from single-process local-only
/// coordination so local-only state can never silently substitute for replicated consensus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[octet::sealed_enum]
pub enum CoordinationExecutionMode {
    ReplicatedRaft,
    LocalOnlySingleProcess,
}

impl CoordinationExecutionMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReplicatedRaft => "replicated-raft",
            Self::LocalOnlySingleProcess => "local-only-single-process",
        }
    }
}

/// Read modes admitted strictly by [`super::LocalOnlyCoordinationBackend`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[octet::sealed_enum]
pub enum LocalOnlyReadMode {
    LocalCommitted,
    LocalStale,
}

impl LocalOnlyReadMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LocalCommitted => "local-committed",
            Self::LocalStale => "local-stale",
        }
    }
}

/// Serializable mirror of [`molten_coordination_core::replicated::RaftFenceToken`].
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
pub struct WireFenceToken {
    pub term: u64,
    pub log_index: u64,
    pub sequence: u64,
}

impl From<molten_coordination_core::replicated::RaftFenceToken> for WireFenceToken {
    fn from(token: molten_coordination_core::replicated::RaftFenceToken) -> Self {
        Self {
            term: token.term,
            log_index: token.log_index,
            sequence: token.sequence,
        }
    }
}

impl From<WireFenceToken> for molten_coordination_core::replicated::RaftFenceToken {
    fn from(token: WireFenceToken) -> Self {
        Self {
            term: token.term,
            log_index: token.log_index,
            sequence: token.sequence,
        }
    }
}

/// Deterministic command replicated through Raft for coordination primitives, service registries,
/// barriers, and Job DAG ownership.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CoordinationCommand {
    AcquireLock {
        key: String,
        owner: String,
        lease_ticks: u64,
        now_tick: u64,
    },
    RenewLock {
        key: String,
        owner: String,
        fence: WireFenceToken,
        lease_ticks: u64,
        now_tick: u64,
    },
    ReleaseLock {
        key: String,
        owner: String,
        fence: WireFenceToken,
    },
    ExpireTick {
        now_tick: u64,
    },
    CreateSemaphore {
        key: String,
        #[serde(rename = "capacity")]
        max_permits: u64,
    },
    AcquireSemaphore {
        key: String,
        holder: String,
        permits: u64,
        lease_ticks: u64,
        now_tick: u64,
    },
    ReleaseSemaphore {
        key: String,
        holder: String,
        fence: WireFenceToken,
    },
    CounterAdd {
        key: String,
        delta: i64,
        fence_resource: Option<(String, WireFenceToken)>,
    },
    CounterCompareAndSwap {
        key: String,
        expected: i64,
        next: i64,
    },
    CampaignLeader {
        group: String,
        candidate: String,
        lease_ticks: u64,
        now_tick: u64,
    },
    RenewLeader {
        group: String,
        leader: String,
        fence: WireFenceToken,
        lease_ticks: u64,
        now_tick: u64,
    },
    StepDownLeader {
        group: String,
        leader: String,
        fence: WireFenceToken,
    },
    ArriveBarrier {
        barrier_id: String,
        participant_id: String,
        required_participants: u64,
    },
    RegisterService {
        service_id: String,
        instance_id: String,
        endpoint_ref: String,
        metadata: std::collections::BTreeMap<String, String>,
        lease_ticks: u64,
        now_tick: u64,
    },
    DeregisterService {
        service_id: String,
        instance_id: String,
        fence: WireFenceToken,
    },
    ClaimJobOwnership {
        job_id: String,
        owner_id: String,
        dag_epoch: u64,
        lease_ticks: u64,
        now_tick: u64,
    },
    AdvanceJobStage {
        job_id: String,
        owner_id: String,
        fence: WireFenceToken,
        stage_ref: String,
    },
    ReleaseJobOwnership {
        job_id: String,
        owner_id: String,
        fence: WireFenceToken,
    },
}

/// Active service registry entry backed by a fenced Raft lease.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ServiceRegistrationEntry {
    pub service_id: String,
    pub instance_id: String,
    pub endpoint_ref: String,
    pub metadata: std::collections::BTreeMap<String, String>,
    pub fence: WireFenceToken,
    pub lease_expires_tick: u64,
}

/// Distributed barrier state entry.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BarrierStateEntry {
    pub barrier_id: String,
    pub required_participants: u64,
    pub arrived: std::collections::BTreeSet<String>,
    pub released: bool,
}

/// Active fenced Job DAG ownership entry.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JobOwnershipEntry {
    pub job_id: String,
    pub owner_id: String,
    pub dag_epoch: u64,
    pub stage_ref: Option<String>,
    pub fence: WireFenceToken,
    pub lease_expires_tick: u64,
}
