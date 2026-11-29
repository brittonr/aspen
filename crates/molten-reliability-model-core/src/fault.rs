//! Closed initial crash-fault matrix; unsupported mechanisms cannot acquire live claims.

/// Upper bound for every generic fault bound, in milliseconds.
pub const MAX_FAULT_BOUND_MS: u64 = 120_000;

/// A guest VM reboot or power loss outlasts the generic bound; only its heal deadline may reach
/// this.
pub const MAX_REBOOT_HEAL_DEADLINE_MS: u64 = 600_000;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Mechanism {
    NoFault,
    ProcessRestart {
        endpoint: alloc::string::String,
        down_ms: u64,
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
pub enum Issue {
    InvalidEndpointCohort,
    InvalidFaultBound,
    UnstableRecoveryBound,
    UnknownFaultEndpoint,
    FaultDurationExceedsHealDeadline,
    InvalidPartitionSides,
    IncompletePartitionCohort,
    InvalidMajoritySet,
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
pub fn admit(profile: &Profile, endpoints: &Endpoints) -> Result<(), Issue> {
    if endpoints.len() < 3 || endpoints.len() > 9 {
        return Err(Issue::InvalidEndpointCohort);
    }
    admit_bounds(profile)?;
    match &profile.fault {
        Mechanism::NoFault => Ok(()),
        Mechanism::ProcessRestart { endpoint, down_ms }
        | Mechanism::VmReboot { endpoint, down_ms }
        | Mechanism::VmPowerLoss { endpoint, down_ms } => {
            if !endpoints.contains(endpoint) {
                return Err(Issue::UnknownFaultEndpoint);
            }
            admit_disruption(*down_ms, profile.heal_deadline_ms)
        }
        Mechanism::MajorityStop {
            endpoints: stopped,
            down_ms,
        } => {
            admit_majority(stopped, endpoints)?;
            admit_disruption(*down_ms, profile.heal_deadline_ms)
        }
        Mechanism::TemporaryPartition {
            left,
            right,
            duration_ms,
        } => {
            admit_disruption(*duration_ms, profile.heal_deadline_ms)?;
            admit_partition(left, right, endpoints)
        }
    }
}

/// Every bound lies in `1..=MAX_FAULT_BOUND_MS`, except a guest VM reboot's or power loss's heal
/// deadline.
fn admit_bounds(profile: &Profile) -> Result<(), Issue> {
    let is_vm_outage = matches!(profile.fault, Mechanism::VmReboot { .. } | Mechanism::VmPowerLoss { .. });
    let heal_limit = if is_vm_outage {
        MAX_REBOOT_HEAL_DEADLINE_MS
    } else {
        MAX_FAULT_BOUND_MS
    };
    if !(1..=heal_limit).contains(&profile.heal_deadline_ms) {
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

/// The stopped endpoints are distinct cohort members forming a strict majority with a survivor.
fn admit_majority(stopped: &[alloc::string::String], endpoints: &Endpoints) -> Result<(), Issue> {
    if stopped.iter().any(|endpoint| !endpoints.contains(endpoint)) {
        return Err(Issue::UnknownFaultEndpoint);
    }
    let distinct: alloc::collections::BTreeSet<&alloc::string::String> = stopped.iter().collect();
    let is_majority = 2 * distinct.len() > endpoints.len();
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
    if left_set.is_empty()
        || right_set.is_empty()
        || left_set.len() != left.len()
        || right_set.len() != right.len()
        || !left_set.is_disjoint(&right_set)
    {
        return Err(Issue::InvalidPartitionSides);
    }
    if left_set.union(&right_set).cloned().collect::<Endpoints>() != *endpoints {
        return Err(Issue::IncompletePartitionCohort);
    }
    Ok(())
}

fn admit_disruption(duration_ms: u64, heal_deadline_ms: u64) -> Result<(), Issue> {
    if duration_ms == 0 {
        return Err(Issue::InvalidFaultBound);
    }
    if duration_ms > heal_deadline_ms {
        return Err(Issue::FaultDurationExceedsHealDeadline);
    }
    Ok(())
}
