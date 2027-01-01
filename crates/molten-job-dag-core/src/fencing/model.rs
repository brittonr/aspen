//! Fence token, ownership phase, claim record, and error types for fenced job DAG claims.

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

    pub fn to_packed_value(self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::build::record("job-fence-token-v1", alloc::vec![
            molten_preserves_core::build::u64_value(self.term),
            molten_preserves_core::build::u64_value(self.log_index),
            molten_preserves_core::build::u64_value(self.sequence),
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
#[octet::sealed_enum]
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
    pub job_ref: alloc::string::String,
    pub owner_node: Option<alloc::string::String>,
    pub worker_session: Option<alloc::string::String>,
    pub fence: JobFenceToken,
    pub lease_until_tick: u64,
    pub phase: JobOwnershipPhase,
    pub attempt: u64,
    pub last_receipt_ref: Option<alloc::string::String>,
    pub last_diagnostic: Option<alloc::string::String>,
}

impl FencedJobClaim {
    /// Canonical packed Preserves representation for evidence and receipt binding.
    pub fn to_packed_value(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::build::record("job-fenced-claim-v1", alloc::vec![
            molten_preserves_core::build::string(super::JOB_FENCED_CLAIM_SCHEMA),
            molten_preserves_core::build::record("job", alloc::vec![molten_preserves_core::build::string(
                &self.job_ref
            )]),
            molten_preserves_core::build::record("owner-node", alloc::vec![
                molten_preserves_core::build::optional_ref_value(self.owner_node.as_deref())
            ]),
            molten_preserves_core::build::record("worker-session", alloc::vec![
                molten_preserves_core::build::optional_ref_value(self.worker_session.as_deref())
            ]),
            molten_preserves_core::build::record("fence", alloc::vec![self.fence.to_packed_value()]),
            molten_preserves_core::build::record("lease-until-tick", alloc::vec![
                molten_preserves_core::build::u64_value(self.lease_until_tick)
            ]),
            molten_preserves_core::build::record("phase", alloc::vec![molten_preserves_core::build::string(
                self.phase.as_str()
            )]),
            molten_preserves_core::build::record("attempt", alloc::vec![molten_preserves_core::build::u64_value(
                self.attempt
            )]),
            molten_preserves_core::build::record("receipt", alloc::vec![
                molten_preserves_core::build::optional_ref_value(self.last_receipt_ref.as_deref())
            ]),
        ])
    }
}

/// Typed refusal reasons for fenced job ownership transitions.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
#[octet::sealed_enum]
pub enum JobFenceError {
    EmptyField(&'static str),
    JobAlreadyRegistered(alloc::string::String),
    JobNotFound(alloc::string::String),
    JobTerminal {
        job_ref: alloc::string::String,
        phase: JobOwnershipPhase,
    },
    TickRegression {
        current_tick: u64,
        presented_tick: u64,
    },
    StaleFenceToken {
        job_ref: alloc::string::String,
        high_water: JobFenceToken,
        presented: JobFenceToken,
    },
    AlreadyHeld {
        job_ref: alloc::string::String,
        holder_node: alloc::string::String,
        lease_until_tick: u64,
    },
    NotClaimed(alloc::string::String),
    OwnerMismatch {
        job_ref: alloc::string::String,
        expected: alloc::string::String,
        presented: alloc::string::String,
    },
    LeaseExpired {
        job_ref: alloc::string::String,
        lease_until_tick: u64,
        now_tick: u64,
    },
    InvalidPhaseTransition {
        job_ref: alloc::string::String,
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

/// Parameters for claiming a job via [`super::FencedJobOwnershipRegistry::claim_job`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobClaimRequest<'a> {
    pub job_ref: &'a str,
    pub owner_node: &'a str,
    pub worker_session: &'a str,
    pub fence: JobFenceToken,
    pub lease_ticks: u64,
    pub now_tick: u64,
}

impl core::error::Error for JobFenceError {}
