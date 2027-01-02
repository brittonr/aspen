//! Closed initial crash-fault matrix; unsupported mechanisms cannot acquire live claims.

/// Upper bound for every generic fault bound, in milliseconds.
pub const MAX_FAULT_BOUND_MS: u64 = 120_000;

/// A guest VM reboot or power loss outlasts the generic bound; only its heal deadline may reach
/// this.
pub const MAX_REBOOT_HEAL_DEADLINE_MS: u64 = 600_000;

/// A snapshot catch-up restart holds its member down for the whole fault phase, so its outage grows
/// with the workload (620 s for about 2,800 fault-phase operations on the R5 cohort). Only its heal
/// deadline may reach this: one hour, the register profile's recovery-timeout cap, which covers the
/// largest admitted plan (4,096 operations) at about 1.1 operations per second.
pub const MAX_CATCH_UP_HEAL_DEADLINE_MS: u64 = crate::profile::MAX_RECOVERY_TIMEOUT_MS;

/// `RELIABILITY_SNAPSHOT_THRESHOLD_ENTRIES` in the live recipe: a member that misses more committed
/// entries than this while it is down must be sent a snapshot.
pub const SNAPSHOT_THRESHOLD_ENTRIES: u64 = 2_048;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[octet::sealed_enum]
pub enum Mechanism {
    NoFault,
    /// Stops the member serving `endpoint` for at least `down_ms`. `snapshot_catch_up` selects the
    /// snapshot catch-up scenario, which holds the member down for the whole fault phase; only then
    /// may the heal deadline reach [`MAX_CATCH_UP_HEAL_DEADLINE_MS`]. Omitted when false.
    ProcessRestart {
        endpoint: alloc::string::String,
        down_ms: u64,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        snapshot_catch_up: bool,
    },
    TemporaryPartition {
        left: alloc::vec::Vec<alloc::string::String>,
        right: alloc::vec::Vec<alloc::string::String>,
        duration_ms: u64,
    },
    /// Stops a strict majority of the cohort, leaving at least one survivor, for `down_ms`.
    MajorityStop {
        endpoints: alloc::vec::Vec<alloc::string::String>,
        down_ms: u64,
    },
    /// Reboots the guest VM serving `endpoint` (`systemctl reboot`) and holds it down for at least
    /// `down_ms`; healed when the guest returns under a new boot id.
    VmReboot {
        endpoint: alloc::string::String,
        down_ms: u64,
    },
    /// Cuts power to the guest VM serving `endpoint` (SIGKILL of its host `cloud-hypervisor-<vm>`
    /// unit, stopped for `down_ms`); healed by a start and the guest's return under a new boot id.
    VmPowerLoss {
        endpoint: alloc::string::String,
        down_ms: u64,
    },
    /// Loses the Raft state of the member serving `endpoint`: stops it, deletes exactly its Raft
    /// namespace (the durable store and its snapshots; identity, grants and authority stay), and
    /// starts it again after `down_ms`. Healed once the member has rebuilt and votes again.
    DiskLoss {
        endpoint: alloc::string::String,
        down_ms: u64,
    },
}

impl Mechanism {
    /// The snapshot catch-up restart: a process restart held for the whole fault phase.
    pub const fn is_snapshot_catch_up(&self) -> bool {
        matches!(self, Self::ProcessRestart {
            snapshot_catch_up: true,
            ..
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub fault: Mechanism,
    pub heal_deadline_ms: u64,
    pub recovery_deadline_ms: u64,
    pub stable_membership_ms: u64,
    pub final_read_deadline_ms: u64,
}

pub const UNSUPPORTED: &[&str] = &[
    "clock",
    "durability",
    "byzantine",
    "queue",
    "lock",
    "transaction",
    "production-readiness",
    "release-eligibility",
    "universal-consensus-correctness",
];

/// Why a fault profile is outside the closed matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Issue {
    InvalidEndpointCohort,
    InvalidFaultBound,
    UnstableRecoveryBound,
    UnknownFaultEndpoint,
    FaultDurationExceedsHealDeadline,
    InvalidPartitionSides,
    IncompletePartitionCohort,
    InvalidMajoritySet,
    CatchUpBelowSnapshotThreshold,
}

impl Issue {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidEndpointCohort => "invalid-endpoint-cohort",
            Self::InvalidFaultBound => "invalid-fault-bound",
            Self::UnstableRecoveryBound => "unstable-recovery-bound",
            Self::UnknownFaultEndpoint => "unknown-fault-endpoint",
            Self::FaultDurationExceedsHealDeadline => "fault-duration-exceeds-heal-deadline",
            Self::InvalidPartitionSides => "invalid-partition-sides",
            Self::IncompletePartitionCohort => "incomplete-partition-cohort",
            Self::InvalidMajoritySet => "invalid-majority-set",
            Self::CatchUpBelowSnapshotThreshold => "catch-up-below-snapshot-threshold",
        }
    }
}

impl core::fmt::Display for Issue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl core::error::Error for Issue {}

type Endpoints = alloc::collections::BTreeSet<alloc::string::String>;

// r[impl molten.consensus.live_fault_profile]
// r[impl molten.consensus.live_disk_loss_fault]
pub fn admit(profile: &Profile, endpoints: &Endpoints) -> Result<(), Issue> {
    if endpoints.len() < 3 || endpoints.len() > 9 {
        return Err(Issue::InvalidEndpointCohort);
    }
    admit_bounds(profile)?;
    debug_assert!((3..=9).contains(&endpoints.len()));
    debug_assert!(profile.stable_membership_ms <= profile.recovery_deadline_ms);
    match &profile.fault {
        Mechanism::NoFault => Ok(()),
        // The catch-up restart's hold is a real timer; only its heal deadline outgrows the bound.
        Mechanism::ProcessRestart { down_ms, .. } if *down_ms > MAX_FAULT_BOUND_MS => Err(Issue::InvalidFaultBound),
        Mechanism::ProcessRestart { endpoint, down_ms, .. }
        | Mechanism::DiskLoss { endpoint, down_ms }
        | Mechanism::VmReboot { endpoint, down_ms }
        | Mechanism::VmPowerLoss { endpoint, down_ms } => {
            if !endpoints.contains(endpoint) {
                return Err(Issue::UnknownFaultEndpoint);
            }
            admit_disruption(DisruptionWindow {
                duration_ms: *down_ms,
                heal_deadline_ms: profile.heal_deadline_ms,
            })
        }
        Mechanism::MajorityStop {
            endpoints: stopped,
            down_ms,
        } => {
            admit_majority(stopped, endpoints)?;
            admit_disruption(DisruptionWindow {
                duration_ms: *down_ms,
                heal_deadline_ms: profile.heal_deadline_ms,
            })
        }
        Mechanism::TemporaryPartition {
            left,
            right,
            duration_ms,
        } => {
            admit_disruption(DisruptionWindow {
                duration_ms: *duration_ms,
                heal_deadline_ms: profile.heal_deadline_ms,
            })?;
            admit_partition(left, right, endpoints)
        }
    }
}

/// The writes a catch-up member misses: those `plan` issues in its fault phase.
pub fn catch_up_writes(plan: &crate::generator::OperationPlan) -> u64 {
    plan.operations
        .iter()
        .filter(|operation| {
            operation.phase == crate::generator::Phase::Fault && operation.function == crate::generator::Function::Write
        })
        .fold(0_u64, |writes, _| writes.saturating_add(1))
}

/// A snapshot catch-up restart is admitted only over a plan with more fault-phase writes than
/// [`SNAPSHOT_THRESHOLD_ENTRIES`], so its member falls behind the leader's compacted prefix and its
/// whole-fault-phase heal deadline is earned. Every other fault admits any plan.
// r[impl molten.consensus.live_catch_up_heal_deadline]
pub fn admit_plan(fault: &Mechanism, plan: &crate::generator::OperationPlan) -> Result<(), Issue> {
    if fault.is_snapshot_catch_up() && catch_up_writes(plan) <= SNAPSHOT_THRESHOLD_ENTRIES {
        return Err(Issue::CatchUpBelowSnapshotThreshold);
    }
    Ok(())
}

/// Every bound lies in `1..=MAX_FAULT_BOUND_MS`, except the heal deadline of a guest VM reboot or
/// power loss and of a snapshot catch-up restart.
fn admit_bounds(profile: &Profile) -> Result<(), Issue> {
    let heal_limit_ms = heal_limit(&profile.fault);
    if !(1..=heal_limit_ms).contains(&profile.heal_deadline_ms) {
        return Err(Issue::InvalidFaultBound);
    }
    for bound in [
        profile.recovery_deadline_ms,
        profile.stable_membership_ms,
        profile.final_read_deadline_ms,
    ] {
        if !(1..=MAX_FAULT_BOUND_MS).contains(&bound) {
            return Err(Issue::InvalidFaultBound);
        }
    }
    if profile.stable_membership_ms > profile.recovery_deadline_ms {
        return Err(Issue::UnstableRecoveryBound);
    }
    Ok(())
}

/// The largest heal deadline `fault` may declare.
// r[impl molten.consensus.live_catch_up_heal_deadline]
const fn heal_limit(fault: &Mechanism) -> u64 {
    match fault {
        Mechanism::ProcessRestart {
            snapshot_catch_up: true,
            ..
        } => MAX_CATCH_UP_HEAL_DEADLINE_MS,
        Mechanism::VmReboot { .. } | Mechanism::VmPowerLoss { .. } => MAX_REBOOT_HEAL_DEADLINE_MS,
        Mechanism::NoFault
        | Mechanism::ProcessRestart { .. }
        | Mechanism::DiskLoss { .. }
        | Mechanism::TemporaryPartition { .. }
        | Mechanism::MajorityStop { .. } => MAX_FAULT_BOUND_MS,
    }
}

/// The stopped endpoints are distinct cohort members forming a strict majority with a survivor.
fn admit_majority(stopped: &[alloc::string::String], endpoints: &Endpoints) -> Result<(), Issue> {
    if stopped.iter().any(|endpoint| !endpoints.contains(endpoint)) {
        return Err(Issue::UnknownFaultEndpoint);
    }
    let distinct: alloc::collections::BTreeSet<&alloc::string::String> = stopped.iter().collect();
    let is_majority = usize::saturating_mul(2, distinct.len()) > endpoints.len();
    let has_survivor = distinct.len() < endpoints.len();
    if distinct.len() != stopped.len() || !is_majority || !has_survivor {
        return Err(Issue::InvalidMajoritySet);
    }
    Ok(())
}

fn admit_partition(
    left: &[alloc::string::String],
    right: &[alloc::string::String],
    endpoints: &Endpoints,
) -> Result<(), Issue> {
    let left_set: Endpoints = left.iter().cloned().collect();
    let right_set: Endpoints = right.iter().cloned().collect();
    let has_empty_side = left_set.is_empty() || right_set.is_empty();
    let has_duplicates = left_set.len() != left.len() || right_set.len() != right.len();
    if has_empty_side || has_duplicates || !left_set.is_disjoint(&right_set) {
        return Err(Issue::InvalidPartitionSides);
    }
    if left_set.union(&right_set).cloned().collect::<Endpoints>() != *endpoints {
        return Err(Issue::IncompletePartitionCohort);
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct DisruptionWindow {
    duration_ms: u64,
    heal_deadline_ms: u64,
}

fn admit_disruption(window: DisruptionWindow) -> Result<(), Issue> {
    if window.duration_ms == 0 {
        return Err(Issue::InvalidFaultBound);
    }
    if window.duration_ms > window.heal_deadline_ms {
        return Err(Issue::FaultDurationExceedsHealDeadline);
    }
    Ok(())
}
