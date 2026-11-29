//! Molten mirrors of the ChaosControl guest-cohort run, fault and replay records.

/// Per-VM protocol rejections the VMM counted while relaying guest records.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProtocolRejections {
    pub byte_bound: u64,
    pub drain_bound: u64,
    pub malformed: u64,
    pub record_bound: u64,
    pub scheduler_claimed: u64,
    pub vm: u64,
}

/// Setup checkpoint a run captured, or that a replay restored.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupSnapshot {
    pub codec: String,
    pub digest: String,
    pub path: String,
    pub schema_version: u64,
    pub store: String,
}

/// `chaoscontrol.guest-cohort-run-config.v1`, the run manifest the runner writes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunConfig {
    pub chunk_ticks: u64,
    pub cmdline: String,
    pub drains: u64,
    pub fault_schedule: Option<String>,
    pub hide_tsc: bool,
    pub host_watchdog_us: String,
    pub interrupted: bool,
    pub memory_mb: u64,
    pub observations: u64,
    pub origin: String,
    pub process_faults_queued: u64,
    pub protocol_rejections: Vec<ProtocolRejections>,
    pub quantum: u64,
    pub random_faults: bool,
    pub replay_of: Option<String>,
    pub schema: String,
    pub seed: u64,
    pub setup_barrier: bool,
    pub setup_complete: Vec<bool>,
    pub setup_snapshot: Option<SetupSnapshot>,
    pub setup_snapshot_decoded_bytes: Option<u64>,
    pub setup_ticks: u64,
    pub setup_ticks_run: u64,
    pub stop_when_drained: bool,
    pub stopped_early: bool,
    pub ticks_requested: u64,
    pub ticks_run: u64,
    pub vcpus_per_vm: u64,
    pub vms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledFault {
    pub at_tick: u64,
    pub label: String,
    /// A unit fault (`"NetworkHeal"`) or one externally tagged fault object.
    pub fault: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessFault {
    pub at_tick: u64,
    pub vm: u64,
    pub target: String,
    pub action: String,
    pub request_id: String,
}

/// `chaoscontrol.guest-cohort-fault-schedule.v1`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaultSchedule {
    pub schema: String,
    pub faults: Vec<ScheduledFault>,
    pub process_faults: Vec<ProcessFault>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaultCounters {
    pub applicable: u64,
    pub application_failed: u64,
    pub applied: u64,
    pub observed: u64,
    pub rejected: u64,
    pub selected: u64,
}

/// Fault-application outcomes. Only the counters are interpreted; the attempt and event logs
/// are bound by the artifact digest.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaultOutcomes {
    pub attempts: Vec<serde::de::IgnoredAny>,
    pub control_events: Vec<serde::de::IgnoredAny>,
    pub counters: FaultCounters,
    pub events: Vec<serde::de::IgnoredAny>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViolationKey {
    pub class: chaoscontrol_smr::SafetyViolationClass,
    pub replica_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ReplayOutcome {
    Verdict {
        verdict: chaoscontrol_smr::SafetyVerdict,
        violations: Vec<ViolationKey>,
    },
    Rejected {
        class: String,
    },
}

/// Mirror of ChaosControl `chaoscontrol_replay_evidence_core::dto::ReplayClass`: a closed
/// snake_case set, so an unknown class fails to decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayClass {
    SnapshotBackedReproduced,
    SnapshotBackedNotReproduced,
    ScheduleOnlyReplayGap,
    MissingSnapshotRef,
    MissingSnapshotArtifact,
    InvalidSnapshotDigest,
    NoBugFound,
    ReplayError,
}

impl ReplayClass {
    /// The producer's snake_case name, as recorded in the receipt.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SnapshotBackedReproduced => "snapshot_backed_reproduced",
            Self::SnapshotBackedNotReproduced => "snapshot_backed_not_reproduced",
            Self::ScheduleOnlyReplayGap => "schedule_only_replay_gap",
            Self::MissingSnapshotRef => "missing_snapshot_ref",
            Self::MissingSnapshotArtifact => "missing_snapshot_artifact",
            Self::InvalidSnapshotDigest => "invalid_snapshot_digest",
            Self::NoBugFound => "no_bug_found",
            Self::ReplayError => "replay_error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayComparison {
    pub first_divergence: Option<String>,
    pub observations_compared: u64,
    pub replay_class: ReplayClass,
    pub scheduler_refs_equal: bool,
}

/// `chaoscontrol.guest-cohort-replay-verdict.v1`, written by `guest-execution-bundle
/// replay-verdict`. It is unsigned; `replay` rechecks each fact the signed replay bundle binds,
/// and the original run's facts it does not bind stay the producer's word.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayVerdict {
    pub comparison: ReplayComparison,
    pub non_claims: Vec<String>,
    pub original_execution_ref: String,
    pub original_outcome: ReplayOutcome,
    pub replay_execution_ref: String,
    pub replay_outcome: ReplayOutcome,
    pub schema: String,
    pub setup_snapshot: SetupSnapshot,
}
