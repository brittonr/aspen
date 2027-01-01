//! Outcomes, deterministic denials, snapshot views, read receipts, and backend errors for
//! [`super::ReplicatedCoordinationBackend`].
// r[impl molten.coordination.replicated_raft_backend]

/// Deterministic success outcome returned by applying a [`super::CoordinationCommand`].
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CoordinationOutcome {
    LockGranted {
        key: String,
        owner: String,
        fence: super::types::WireFenceToken,
        lease_expires_tick: u64,
    },
    LockReleased {
        key: String,
        owner: String,
        fence: super::types::WireFenceToken,
    },
    TickExpired {
        now_tick: u64,
        total_expired: u64,
    },
    SemaphoreConfigured {
        key: String,
        #[serde(rename = "capacity")]
        max_permits: u64,
    },
    SemaphoreGranted {
        key: String,
        holder: String,
        permits: u64,
        fence: super::types::WireFenceToken,
        lease_expires_tick: u64,
    },
    SemaphoreReleased {
        key: String,
        holder: String,
        fence: super::types::WireFenceToken,
    },
    CounterUpdated {
        key: String,
        value: i64,
    },
    LeaderElected {
        group: String,
        leader: String,
        fence: super::types::WireFenceToken,
        lease_expires_tick: u64,
    },
    LeaderSteppedDown {
        group: String,
        leader: String,
        fence: super::types::WireFenceToken,
    },
    BarrierUpdated {
        barrier_id: String,
        arrived_count: u64,
        required_participants: u64,
        released: bool,
    },
    ServiceRegistered(super::types::ServiceRegistrationEntry),
    ServiceDeregistered {
        service_id: String,
        instance_id: String,
        fence: super::types::WireFenceToken,
    },
    JobOwnershipClaimed(super::types::JobOwnershipEntry),
    JobStageAdvanced(super::types::JobOwnershipEntry),
    JobOwnershipReleased {
        job_id: String,
        owner_id: String,
        fence: super::types::WireFenceToken,
    },
}

/// Deterministic application-level denial returned inside a committed Raft response.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CoordinationDenial {
    LockHeld {
        key: String,
        holder: String,
        expires_tick: u64,
    },
    StaleFenceToken {
        resource: String,
        presented: super::types::WireFenceToken,
        highest_known: super::types::WireFenceToken,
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
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[octet::sealed_enum]
pub enum AppliedCoordinationResult {
    Applied(CoordinationOutcome),
    Denied(CoordinationDenial),
}

/// Serializable read-only snapshot of coordination state returned by read barriers.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CoordinationSnapshotView {
    pub last_applied_index: u64,
    pub last_applied_term: u64,
    pub logical_tick: u64,
    pub locks: std::collections::BTreeMap<String, (String, super::types::WireFenceToken, u64)>,
    pub counters: std::collections::BTreeMap<String, i64>,
    pub elections: std::collections::BTreeMap<String, (String, super::types::WireFenceToken, u64)>,
    pub services: std::collections::BTreeMap<String, super::types::ServiceRegistrationEntry>,
    pub barriers: std::collections::BTreeMap<String, super::types::BarrierStateEntry>,
    pub jobs: std::collections::BTreeMap<String, super::types::JobOwnershipEntry>,
}

/// Receipt proving how a coordination read was served (`linearizable`, `local-stale`, etc.).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CoordinationReadReceipt {
    pub execution_mode: super::types::CoordinationExecutionMode,
    pub read_mode: String,
    pub observed_index: u64,
    pub observed_term: u64,
    pub snapshot: CoordinationSnapshotView,
}

/// Typed errors returned by [`super::ReplicatedCoordinationBackend`] and
/// [`super::LocalOnlyCoordinationBackend`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CoordinationBackendError {
    LeaseReadDenied { reason: String },
    LinearizableDeniedInLocalOnlyMode { reason: String },
    Denied(CoordinationDenial),
    Runtime(crate::member::NodeError),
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

impl From<crate::member::NodeError> for CoordinationBackendError {
    fn from(err: crate::member::NodeError) -> Self {
        match err {
            crate::member::NodeError::UnsupportedReadMode {
                mode: molten_raft_core::model::ReadMode::Lease,
                reason,
            } => Self::LeaseReadDenied { reason },
            other => Self::Runtime(other),
        }
    }
}
