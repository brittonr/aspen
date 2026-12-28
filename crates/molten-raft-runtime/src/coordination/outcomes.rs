//! Outcomes, deterministic denials, snapshot views, read receipts, and backend errors for
//! [`super::ReplicatedCoordinationBackend`].
// r[impl molten.coordination.replicated_raft_backend]

use std::collections::BTreeMap;

use molten_raft_core::model::ReadMode;
use serde::Deserialize;
use serde::Serialize;

use super::types::BarrierStateEntry;
use super::types::CoordinationExecutionMode;
use super::types::JobOwnershipEntry;
use super::types::ServiceRegistrationEntry;
use super::types::WireFenceToken;
use crate::node::RuntimeError;

/// Deterministic success outcome returned by applying a [`super::CoordinationCommand`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoordinationOutcome {
    LockGranted {
        key: String,
        owner: String,
        fence: WireFenceToken,
        lease_expires_tick: u64,
    },
    LockReleased {
        key: String,
        owner: String,
        fence: WireFenceToken,
    },
    TickExpired {
        now_tick: u64,
        total_expired: u64,
    },
    SemaphoreConfigured {
        key: String,
        capacity: u64,
    },
    SemaphoreGranted {
        key: String,
        holder: String,
        permits: u64,
        fence: WireFenceToken,
        lease_expires_tick: u64,
    },
    SemaphoreReleased {
        key: String,
        holder: String,
        fence: WireFenceToken,
    },
    CounterUpdated {
        key: String,
        value: i64,
    },
    LeaderElected {
        group: String,
        leader: String,
        fence: WireFenceToken,
        lease_expires_tick: u64,
    },
    LeaderSteppedDown {
        group: String,
        leader: String,
        fence: WireFenceToken,
    },
    BarrierUpdated {
        barrier_id: String,
        arrived_count: u64,
        required_participants: u64,
        released: bool,
    },
    ServiceRegistered(ServiceRegistrationEntry),
    ServiceDeregistered {
        service_id: String,
        instance_id: String,
        fence: WireFenceToken,
    },
    JobOwnershipClaimed(JobOwnershipEntry),
    JobStageAdvanced(JobOwnershipEntry),
    JobOwnershipReleased {
        job_id: String,
        owner_id: String,
        fence: WireFenceToken,
    },
}

/// Deterministic application-level denial returned inside a committed Raft response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoordinationDenial {
    LockHeld {
        key: String,
        holder: String,
        expires_tick: u64,
    },
    StaleFenceToken {
        resource: String,
        presented: WireFenceToken,
        highest_known: WireFenceToken,
    },
    OwnerMismatch {
        resource: String,
        expected: String,
        presented: String,
    },
    NotFound {
        resource: String,
    },
    Rejected(String),
}

/// Wire response returned by [`super::ReplicatedCoordinationStateMachine::apply`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppliedCoordinationResult {
    Applied(CoordinationOutcome),
    Denied(CoordinationDenial),
}

/// Serializable read-only snapshot of coordination state returned by read barriers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinationSnapshotView {
    pub last_applied_index: u64,
    pub last_applied_term: u64,
    pub logical_tick: u64,
    pub locks: BTreeMap<String, (String, WireFenceToken, u64)>,
    pub counters: BTreeMap<String, i64>,
    pub elections: BTreeMap<String, (String, WireFenceToken, u64)>,
    pub services: BTreeMap<String, ServiceRegistrationEntry>,
    pub barriers: BTreeMap<String, BarrierStateEntry>,
    pub jobs: BTreeMap<String, JobOwnershipEntry>,
}

/// Receipt proving how a coordination read was served (`linearizable`, `local-stale`, etc.).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinationReadReceipt {
    pub execution_mode: CoordinationExecutionMode,
    pub read_mode: String,
    pub observed_index: u64,
    pub observed_term: u64,
    pub snapshot: CoordinationSnapshotView,
}

/// Typed errors returned by [`super::ReplicatedCoordinationBackend`] and
/// [`super::LocalOnlyCoordinationBackend`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoordinationBackendError {
    LeaseReadDenied { reason: String },
    LinearizableDeniedInLocalOnlyMode { reason: String },
    Denied(CoordinationDenial),
    Runtime(RuntimeError),
    Codec(String),
}

impl std::fmt::Display for CoordinationBackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LeaseReadDenied { reason } => write!(f, "ReadMode::Lease denied: {reason}"),
            Self::LinearizableDeniedInLocalOnlyMode { reason } => {
                write!(f, "ReadMode::Linearizable denied in local-only mode: {reason}")
            }
            Self::Denied(denial) => write!(f, "coordination operation denied: {denial:?}"),
            Self::Runtime(err) => write!(f, "coordination runtime error: {err}"),
            Self::Codec(msg) => write!(f, "coordination codec error: {msg}"),
        }
    }
}

impl std::error::Error for CoordinationBackendError {}

impl From<RuntimeError> for CoordinationBackendError {
    fn from(err: RuntimeError) -> Self {
        match err {
            RuntimeError::UnsupportedReadMode {
                mode: ReadMode::Lease,
                reason,
            } => Self::LeaseReadDenied { reason },
            other => Self::Runtime(other),
        }
    }
}
