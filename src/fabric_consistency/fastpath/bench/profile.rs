//! The Rust mirror of `config/consensus-fastpath/benchmark-profile.ncl`: the two benchmark
//! profiles, their four arms, and the threshold set they are measured against, whose status stays
//! unaccepted (H3). `checks.consensus-fastpath-model-profile` pins the Nickel values mirrored here.

type Shell = super::super::codec::script::Shell;
type LedgerArm = molten_fastpath_core::acceleration::ledger::BenchmarkArm;

pub(super) const THRESHOLDS_REF: &str = "loopback-diagnostic-thresholds-v1";
const SMOKE_ARM_SECONDS: u64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(super) enum Arm {
    Base,
    AccelerationDisabled,
    FixedAttempt,
    Adaptive,
}

impl Arm {
    pub(super) const ALL: [Self; 4] = [Self::Base, Self::AccelerationDisabled, Self::FixedAttempt, Self::Adaptive];

    /// The service each child of the arm runs.
    pub(super) fn shell(self) -> Shell {
        match self {
            Self::Base => Shell::Absent,
            Self::AccelerationDisabled => Shell::Disabled,
            Self::FixedAttempt => Shell::Admitted,
            Self::Adaptive => Shell::Adaptive,
        }
    }

    pub(super) fn ledger(self) -> LedgerArm {
        match self {
            Self::Base => LedgerArm::Base,
            Self::AccelerationDisabled => LedgerArm::AccelerationDisabled,
            Self::FixedAttempt => LedgerArm::FixedAttempt,
            Self::Adaptive => LedgerArm::Adaptive,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::AccelerationDisabled => "disabled",
            Self::FixedAttempt => "fixed",
            Self::Adaptive => "adaptive",
        }
    }

    /// Whether the arm's children run an active fast path.
    pub(super) fn runs_fast_path(self) -> bool {
        matches!(self, Self::FixedAttempt | Self::Adaptive)
    }
}

/// The mirrored profiles' fault schedule; the Nickel contract also admits `none`, which no
/// profile selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(super) enum FaultSchedule {
    MinorityPartition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct WorkloadSpec {
    pub(super) benchmark_id: &'static str,
    pub(super) version: u64,
    pub(super) replicas: usize,
    pub(super) warmup_operations: u64,
    pub(super) latency_operations: u64,
    pub(super) batch_operations: u64,
    pub(super) hot_key_every: u64,
    pub(super) max_arm: std::time::Duration,
    pub(super) fault: FaultSchedule,
}

impl WorkloadSpec {
    /// The profile's ref: its benchmark id and version.
    pub(super) fn profile_ref(&self) -> String {
        format!("{}@{}", self.benchmark_id, self.version)
    }
}

/// `loopback_smoke`: the CI smoke run. Its puts fit the live base replica's durable log, which
/// never compacts and holds 128 records, with every arm's election and partition beside them.
pub(super) fn smoke() -> WorkloadSpec {
    WorkloadSpec {
        benchmark_id: "fastpath-loopback-smoke-v1",
        version: 1,
        replicas: crate::fabric_consistency::raft::THREE_STATIC_VOTERS,
        warmup_operations: 1,
        latency_operations: 4,
        batch_operations: 4,
        hot_key_every: 2,
        max_arm: std::time::Duration::from_secs(SMOKE_ARM_SECONDS),
        fault: FaultSchedule::MinorityPartition,
    }
}
