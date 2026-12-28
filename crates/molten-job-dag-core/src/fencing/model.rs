//! Fence token, ownership phase, claim record, and error types for fenced job DAG claims.

use alloc::string::String;
use alloc::vec;

use molten_preserves_core::build::optional_ref_value;
use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::build::u64_value;
use molten_preserves_core::model::PackedValue;

use super::JOB_FENCED_CLAIM_SCHEMA;

/// Strictly monotonic Raft fencing token guarding job ownership transitions.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(PartialOrd)]
#[derive(Ord)]
#[derive(Hash)]
pub struct JobFenceToken {
    pub term: u64,
    pub log_index: u64,
    pub sequence: u64,
}

impl JobFenceToken {
    pub const ZERO: Self = Self {
        term: 0,
        log_index: 0,
        sequence: 0,
    };

    pub fn to_packed_value(self) -> PackedValue {
        record("job-fence-token-v1", vec![
            u64_value(self.term),
            u64_value(self.log_index),
            u64_value(self.sequence),
        ])
    }
}

/// Lifecycle phase of a fenced job DAG execution.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(PartialOrd)]
#[derive(Ord)]
#[derive(Hash)]
pub enum JobOwnershipPhase {
    Queued,
    Claimed,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl JobOwnershipPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Claimed => "claimed",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }
}

/// Committed ownership record for a single job DAG.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct FencedJobClaim {
    pub job_ref: String,
    pub owner_node: Option<String>,
    pub worker_session: Option<String>,
    pub fence: JobFenceToken,
    pub lease_until_tick: u64,
    pub phase: JobOwnershipPhase,
    pub attempt: u64,
    pub last_receipt_ref: Option<String>,
    pub last_diagnostic: Option<String>,
}

impl FencedJobClaim {
    /// Canonical packed Preserves representation for evidence and receipt binding.
    pub fn to_packed_value(&self) -> PackedValue {
        record("job-fenced-claim-v1", vec![
            string(JOB_FENCED_CLAIM_SCHEMA),
            record("job", vec![string(&self.job_ref)]),
            record("owner-node", vec![optional_ref_value(self.owner_node.as_deref())]),
            record("worker-session", vec![optional_ref_value(self.worker_session.as_deref())]),
            record("fence", vec![self.fence.to_packed_value()]),
            record("lease-until-tick", vec![u64_value(self.lease_until_tick)]),
            record("phase", vec![string(self.phase.as_str())]),
            record("attempt", vec![u64_value(self.attempt)]),
            record("receipt", vec![optional_ref_value(self.last_receipt_ref.as_deref())]),
        ])
    }
}

/// Typed refusal reasons for fenced job ownership transitions.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub enum JobFenceError {
    EmptyField(&'static str),
    JobAlreadyRegistered(String),
    JobNotFound(String),
    JobTerminal {
        job_ref: String,
        phase: JobOwnershipPhase,
    },
    TickRegression {
        current_tick: u64,
        presented_tick: u64,
    },
    StaleFenceToken {
        job_ref: String,
        high_water: JobFenceToken,
        presented: JobFenceToken,
    },
    AlreadyHeld {
        job_ref: String,
        holder_node: String,
        lease_until_tick: u64,
    },
    NotClaimed(String),
    OwnerMismatch {
        job_ref: String,
        expected: String,
        presented: String,
    },
    LeaseExpired {
        job_ref: String,
        lease_until_tick: u64,
        now_tick: u64,
    },
    InvalidPhaseTransition {
        job_ref: String,
        from: JobOwnershipPhase,
        to: JobOwnershipPhase,
    },
}

impl core::fmt::Display for JobFenceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EmptyField(field) => write!(formatter, "job fence field `{field}` must not be empty"),
            Self::JobAlreadyRegistered(job_ref) => write!(formatter, "job `{job_ref}` is already registered"),
            Self::JobNotFound(job_ref) => write!(formatter, "job `{job_ref}` is not registered"),
            Self::JobTerminal { job_ref, phase } => {
                write!(formatter, "job `{job_ref}` is terminal in phase `{}`", phase.as_str())
            }
            Self::TickRegression {
                current_tick,
                presented_tick,
            } => write!(formatter, "logical tick {presented_tick} regressed below {current_tick}"),
            Self::StaleFenceToken {
                job_ref,
                high_water,
                presented,
            } => write!(
                formatter,
                "stale Raft fence token for job `{job_ref}`: presented {presented:?}, required >= {high_water:?}"
            ),
            Self::AlreadyHeld {
                job_ref,
                holder_node,
                lease_until_tick,
            } => write!(formatter, "job `{job_ref}` is actively held by `{holder_node}` until tick {lease_until_tick}"),
            Self::NotClaimed(job_ref) => write!(formatter, "job `{job_ref}` has no active owner claim"),
            Self::OwnerMismatch {
                job_ref,
                expected,
                presented,
            } => write!(formatter, "job `{job_ref}` owner mismatch: expected `{expected}`, presented `{presented}`"),
            Self::LeaseExpired {
                job_ref,
                lease_until_tick,
                now_tick,
            } => write!(formatter, "job `{job_ref}` lease expired at tick {lease_until_tick} (now={now_tick})"),
            Self::InvalidPhaseTransition { job_ref, from, to } => {
                write!(formatter, "invalid phase transition for job `{job_ref}`: {} -> {}", from.as_str(), to.as_str())
            }
        }
    }
}

impl core::error::Error for JobFenceError {}
