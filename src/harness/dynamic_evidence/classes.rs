//! Dedicated dynamic evidence classes, admissible dynamic run kinds, and capability family
//! inventories aligned with `config/consensus-production-admission/dynamic-declaration.ncl` and
//! `config/capability-report/capabilities.json`.
//!
//! Strictly disjoint from static `PRODUCTION_EVIDENCE_CLASSES` (`live-raft-static-v1`).

mod schema_consts {
    pub const DYNAMIC_DECLARATION_SCHEMA: &str = "molten.consensus.dynamic-environment-declaration.v1";
    pub const DYNAMIC_ALGORITHM_PROFILE: &str = "raft";
    pub const DYNAMIC_PROFILE_VERSION: &str = "live-raft-dynamic-v1";
    pub const DYNAMIC_IMPLEMENTATION_ID: &str = "live-raft-dynamic-v1";
    pub const STATIC_PROFILES_FORBIDDEN: [&str; 2] = ["live-raft-static-v1", "live-raft-static-5-v1"];

    pub const DYNAMIC_BUNDLE_SCHEMA: &str = "molten.dynamic-evidence-bundle.v1";
    pub const DYNAMIC_BUNDLE_INPUT_SCHEMA: &str = "molten.dynamic-evidence-bundle-input.v1";
    pub const DYNAMIC_SUMMARY_SCHEMA: &str = "molten.dynamic-cohort-campaign-summary.v1";
    pub const DYNAMIC_SELECTION_SCHEMA: &str = "molten.dynamic-cohort-campaign-selection.v1";
    pub const PLACEMENT_READBACK_SCHEMA: &str = "molten.host-layer-placement-readback.v1";
    pub const FAMILY_EVIDENCE_SCHEMA: &str = "molten.capability-family-evidence.v1";
}

mod inventory_consts {
    pub const PLACEMENT_MODE_HOST_LAYER: &str = "host-layer-placement-readback-v1";
    pub const PLACEMENT_MODE_NIXOS_VM_LOCAL: &str = "hermetic-nixos-vm-local-only";

    pub const REQUIRED_REJECTED_SIMULATED_BACKENDS: [&str; 3] = ["patchbay", "loopback", "in-process"];

    /// Dedicated dynamic evidence classes (exact order of `dynamic-declaration.ncl`).
    // r[impl molten.consensus.multihost_dynamic_raft_qualification]
    pub const DYNAMIC_EVIDENCE_CLASSES: [&str; 9] = [
        "dynamic-separate-process-identity",
        "dynamic-reconfiguration-3-4-3",
        "dynamic-partition-recovery",
        "dynamic-process-kill-recovery",
        "dynamic-vm-reboot-recovery",
        "dynamic-single-member-disk-loss",
        "dynamic-stale-epoch-fencing",
        "dynamic-placement-readback",
        "dynamic-bounded-resources",
    ];

    /// Exact `nixos-vm` capability families from `config/capability-report/capabilities.json`.
    // r[impl molten.capability_qualification.native_cross_host_producers]
    pub const NIXOS_VM_FAMILIES: [&str; 5] = [
        "durable-restart-nixos-vm",
        "post-effect-uncertainty-nixos-vm",
        "frame-and-fencing-nixos-vm",
        "restore-current-admission-nixos-vm",
        "quorum-loss-and-recovery-nixos-vm",
    ];

    /// Exact `cross-host` capability families from `config/capability-report/capabilities.json`.
    // r[impl molten.capability_qualification.native_cross_host_producers]
    pub const CROSS_HOST_FAMILIES: [&str; 4] = [
        "durable-restart-cross-host",
        "post-effect-uncertainty-cross-host",
        "remote-frame-cross-host",
        "quorum-loss-and-recovery-cross-host",
    ];

    /// Exact canonical order matching `admissible_dynamic_run_kinds` in `dynamic-declaration.ncl`.
    pub const ADMISSIBLE_DYNAMIC_RUN_KINDS: [&str; 10] = [
        "no-fault",
        "dynamic-reconfiguration-3-4-3",
        "partition",
        "process-kill",
        "vm-reboot",
        "vm-power-loss",
        "single-member-disk-loss",
        "stale-epoch-replay",
        "placement-readback-probe",
        "resource-soak",
    ];

    /// Exact class -> admissible dynamic run kinds mapping. Notice
    /// `dynamic-single-member-disk-loss` admits ONLY `SingleMemberDiskLoss` (never `VmReboot`),
    /// preventing reboot substitution.
    // r[impl molten.consensus.multihost_dynamic_raft_qualification]
    pub const DYNAMIC_CLASS_RUN_KINDS: [(&str, &[super::DynamicRunKind]); 9] = [
        ("dynamic-separate-process-identity", &[super::DynamicRunKind::NoFault]),
        ("dynamic-reconfiguration-3-4-3", &[super::DynamicRunKind::DynamicReconfiguration343]),
        ("dynamic-partition-recovery", &[super::DynamicRunKind::Partition]),
        ("dynamic-process-kill-recovery", &[super::DynamicRunKind::ProcessKill]),
        ("dynamic-vm-reboot-recovery", &[super::DynamicRunKind::VmReboot, super::DynamicRunKind::VmPowerLoss]),
        ("dynamic-single-member-disk-loss", &[super::DynamicRunKind::SingleMemberDiskLoss]),
        ("dynamic-stale-epoch-fencing", &[super::DynamicRunKind::StaleEpochReplay]),
        ("dynamic-placement-readback", &[super::DynamicRunKind::PlacementReadbackProbe]),
        ("dynamic-bounded-resources", &[super::DynamicRunKind::ResourceSoak]),
    ];
}

pub use self::inventory_consts::*;
pub use self::schema_consts::*;

/// Admissible dynamic run kinds consumed by `verify-dynamic-evidence-bundle`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum DynamicRunKind {
    NoFault,
    #[serde(rename = "dynamic-reconfiguration-3-4-3")]
    DynamicReconfiguration343,
    Partition,
    ProcessKill,
    VmReboot,
    VmPowerLoss,
    SingleMemberDiskLoss,
    StaleEpochReplay,
    PlacementReadbackProbe,
    ResourceSoak,
}

impl DynamicRunKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoFault => "no-fault",
            Self::DynamicReconfiguration343 => "dynamic-reconfiguration-3-4-3",
            Self::Partition => "partition",
            Self::ProcessKill => "process-kill",
            Self::VmReboot => "vm-reboot",
            Self::VmPowerLoss => "vm-power-loss",
            Self::SingleMemberDiskLoss => "single-member-disk-loss",
            Self::StaleEpochReplay => "stale-epoch-replay",
            Self::PlacementReadbackProbe => "placement-readback-probe",
            Self::ResourceSoak => "resource-soak",
        }
    }
}

/// The dynamic run kinds `class` admits; empty for unknown or static-only classes.
pub fn admissible_dynamic_run_kinds(class: &str) -> &'static [DynamicRunKind] {
    DYNAMIC_CLASS_RUN_KINDS.iter().find(|(name, _)| *name == class).map_or(&[], |(_, kinds)| *kinds)
}

/// Whether `class` belongs to the static H1 production allowlist.
pub fn is_static_production_class(class: &str) -> bool {
    molten_coordination_core::roster::PRODUCTION_EVIDENCE_CLASSES.contains(&class)
}

/// Whether `profile` is one of the forbidden static Raft profile versions.
pub fn is_forbidden_static_profile(profile: &str) -> bool {
    STATIC_PROFILES_FORBIDDEN.contains(&profile)
}

/// Whether `backend` is a dev-only simulated or loopback network backend that MUST be rejected for
/// `nixos-vm` and `cross-host` qualification.
pub fn is_rejected_simulated_backend(backend: &str) -> bool {
    let lower = backend.to_ascii_lowercase();
    REQUIRED_REJECTED_SIMULATED_BACKENDS
        .iter()
        .any(|forbidden| lower == *forbidden || lower.starts_with(&format!("{forbidden}-")))
}
