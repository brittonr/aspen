//! The one table of which campaign run kinds evidence each production evidence class. Bundle
//! assembly and verification refuse a run whose re-judged kind its class does not admit.

/// What one retained campaign run proves once its content is re-judged: a workload run's fault
/// mechanism, or a non-workload scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RunKind {
    NoFault,
    ProcessRestart,
    /// A process restart held down for the whole fault phase (`snapshot_catch_up`).
    SnapshotCatchUp,
    TemporaryPartition,
    MajorityStop,
    VmReboot,
    VmPowerLoss,
    DiskLoss,
    StaleEpochReplay,
    MembershipProbes,
    ResourceSoak,
    OperatorRecovery,
}

impl RunKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoFault => "no-fault",
            Self::ProcessRestart => "process-restart",
            Self::SnapshotCatchUp => "snapshot-catch-up-restart",
            Self::TemporaryPartition => "temporary-partition",
            Self::MajorityStop => "majority-stop",
            Self::VmReboot => "vm-reboot",
            Self::VmPowerLoss => "vm-power-loss",
            Self::DiskLoss => "disk-loss",
            Self::StaleEpochReplay => "stale-epoch-replay",
            Self::MembershipProbes => "membership-probes",
            Self::ResourceSoak => "resource-soak",
            Self::OperatorRecovery => "operator-recovery",
        }
    }

    /// The kind of a workload run that selected `mechanism`.
    pub const fn of_mechanism(mechanism: &crate::live_reliability::fault::Mechanism) -> Self {
        match mechanism {
            crate::live_reliability::fault::Mechanism::NoFault => Self::NoFault,
            crate::live_reliability::fault::Mechanism::ProcessRestart {
                snapshot_catch_up: true,
                ..
            } => Self::SnapshotCatchUp,
            crate::live_reliability::fault::Mechanism::ProcessRestart { .. } => Self::ProcessRestart,
            crate::live_reliability::fault::Mechanism::TemporaryPartition { .. } => Self::TemporaryPartition,
            crate::live_reliability::fault::Mechanism::MajorityStop { .. } => Self::MajorityStop,
            crate::live_reliability::fault::Mechanism::VmReboot { .. } => Self::VmReboot,
            crate::live_reliability::fault::Mechanism::VmPowerLoss { .. } => Self::VmPowerLoss,
            crate::live_reliability::fault::Mechanism::DiskLoss { .. } => Self::DiskLoss,
        }
    }
}

/// Each production evidence class, in `PRODUCTION_EVIDENCE_CLASSES` order, with the run kinds that
/// evidence it. Every kind is one a live cohort campaign produces.
// r[impl molten.fabric_consistency.production_evidence_classes]
pub const CLASS_RUN_KINDS: [(&str, &[RunKind]); 15] = [
    // Each member's signed readiness names its own node id, probe key, startup and source refs.
    ("separate-process-identity", &[RunKind::NoFault]),
    // Each member keeps and recovers its own durable state across a power cut. A no-fault run
    // exercises no persistence, so it does not evidence this class.
    ("separate-durable-namespaces", &[RunKind::VmPowerLoss]),
    // Peer transport is admitted per session; a partition drops it and the cohort heals.
    ("admitted-live-transport", &[RunKind::NoFault, RunKind::TemporaryPartition]),
    ("quorum-formation-and-loss", &[RunKind::MajorityStop]),
    ("elections", &[RunKind::MajorityStop, RunKind::ProcessRestart, RunKind::VmReboot]),
    ("commit", &[RunKind::NoFault, RunKind::TemporaryPartition]),
    ("read-currentness", &[RunKind::NoFault, RunKind::TemporaryPartition]),
    ("crash-and-restart", &[RunKind::ProcessRestart, RunKind::VmReboot]),
    ("durable-recovery", &[RunKind::VmPowerLoss]),
    ("single-member-disk-loss", &[RunKind::DiskLoss]),
    ("snapshot-catch-up", &[RunKind::SnapshotCatchUp]),
    ("stale-epoch-fencing", &[RunKind::StaleEpochReplay]),
    ("placement-and-membership", &[RunKind::MembershipProbes]),
    ("bounded-resources", &[RunKind::ResourceSoak]),
    ("operator-recovery", &[RunKind::OperatorRecovery]),
];

/// The run kinds `class` admits; none for an unknown class.
pub fn admissible(class: &str) -> &'static [RunKind] {
    CLASS_RUN_KINDS.iter().find(|(name, _)| *name == class).map_or(&[], |(_, kinds)| kinds)
}
