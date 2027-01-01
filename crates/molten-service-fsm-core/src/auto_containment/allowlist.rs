//! Compile-time non-overridable protected rescue allowlist and containment bounds.

/// Hard SLO ceiling in milliseconds for fleet-wide mid-stream capability revocation over
/// `molten/observe/1`.
pub const MAX_CONTAINMENT_REVOCATION_SLO_MS: u64 = 100;
/// Maximum number of active lease/session/stream/assertion refs carried in one observation.
pub const MAX_CONTAINMENT_REFS: u64 = 256;
/// Maximum byte length of canonical text fields in eBPF containment records.
pub const MAX_CONTAINMENT_TEXT_BYTES: u64 = 512;
/// Canonical schema tag for [`super::model::ContainmentActionPlan`] canonical digest hashing.
pub const CONTAINMENT_ACTION_PLAN_SCHEMA: &str = "molten.ebpf.auto-containment-plan.v1";

pub(super) const NIX_STORE_PREFIX: &str = "/nix/store/";
pub(super) const MANTLE_STORE_PREFIX: &str = "/mantle/store/";
pub(super) const BLAKE3_PREFIX: &str = "blake3:";

/// Unit-name matching discipline for a compile-time protected rescue entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum ProtectedUnitMatch {
    Exact(&'static str),
    Prefix(&'static str),
}

/// One compile-time, non-overridable protected rescue allowlist rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtectedRescueEntry {
    pub rescue_id: &'static str,
    pub unit_match: ProtectedUnitMatch,
    pub cgroup_prefix: &'static str,
    pub required_store_prefix: &'static str,
    pub required_store_binary_suffix: &'static str,
    pub critical_alert_code: &'static str,
}

/// Compile-time, non-overridable protected rescue allowlist unconditionally exempting
/// `onixos-rescue-iroh`, local serial/TTY consoles, and break-glass local recovery binaries
/// verified by immutable `/nix/store/...` path + BLAKE3 digest + systemd unit/cgroup.
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub const PROTECTED_RESCUE_ALLOWLIST: &[ProtectedRescueEntry] = &[
    ProtectedRescueEntry {
        rescue_id: "onixos-rescue-iroh",
        unit_match: ProtectedUnitMatch::Exact("onixos-rescue-iroh.service"),
        cgroup_prefix: "system.slice/onixos-rescue-iroh.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/onixos-rescue-iroh",
        critical_alert_code: "protected-rescue-exempt-onixos-rescue-iroh",
    },
    ProtectedRescueEntry {
        rescue_id: "local-serial-getty",
        unit_match: ProtectedUnitMatch::Prefix("serial-getty@"),
        cgroup_prefix: "system.slice/system-serial\\x2dgetty.slice",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/sbin/agetty",
        critical_alert_code: "protected-rescue-exempt-serial-getty",
    },
    ProtectedRescueEntry {
        rescue_id: "local-tty-getty",
        unit_match: ProtectedUnitMatch::Prefix("getty@tty"),
        cgroup_prefix: "system.slice/system-getty.slice",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/sbin/agetty",
        critical_alert_code: "protected-rescue-exempt-tty-getty",
    },
    ProtectedRescueEntry {
        rescue_id: "local-emergency-console",
        unit_match: ProtectedUnitMatch::Exact("emergency.service"),
        cgroup_prefix: "system.slice/emergency.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/sh",
        critical_alert_code: "protected-rescue-exempt-emergency-console",
    },
    ProtectedRescueEntry {
        rescue_id: "local-rescue-console",
        unit_match: ProtectedUnitMatch::Exact("rescue.service"),
        cgroup_prefix: "system.slice/rescue.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/sh",
        critical_alert_code: "protected-rescue-exempt-rescue-console",
    },
    ProtectedRescueEntry {
        rescue_id: "aspen-break-glass-recovery",
        unit_match: ProtectedUnitMatch::Exact("aspen-break-glass-recovery.service"),
        cgroup_prefix: "system.slice/aspen-break-glass-recovery.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/aspen-break-glass-recovery",
        critical_alert_code: "protected-rescue-exempt-break-glass-recovery",
    },
    ProtectedRescueEntry {
        rescue_id: "aspen-console-hardware-recovery",
        unit_match: ProtectedUnitMatch::Exact("aspen-console-hardware-recovery.service"),
        cgroup_prefix: "system.slice/aspen-console-hardware-recovery.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/aspen-console-hardware-recovery",
        critical_alert_code: "protected-rescue-exempt-hardware-console-recovery",
    },
];

/// Generation-pinned immutable `/nix/store/...` binary digest bound to one compiled
/// [`ProtectedRescueEntry::rescue_id`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedRescueBinaryDigest {
    pub rescue_id: alloc::string::String,
    pub immutable_store_path: alloc::string::String,
    pub binary_digest_ref: alloc::string::String,
}
