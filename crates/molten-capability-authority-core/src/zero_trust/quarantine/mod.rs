//! Pure `#![no_std]` authority-gated policy witness for eBPF auto-containment cross-checked
//! against compile-time [`PROTECTED_RESCUE_ALLOWLIST`] (Zero-Trust `t10`).
//!
//! Guarantees that unauthenticated callers can NEVER rotate `pinned_rescue_digests` or activate
//! auto-containment policy updates, and that NO runtime policy update can remove, weaken, or
//! override ANY entry of [`PROTECTED_RESCUE_ALLOWLIST`].

mod fault;
mod gate;
mod rules;

pub use fault::ContainmentAuthorityWitnessError;
pub use gate::AutoContainmentPolicyAdmissionReceipt;
pub use gate::AutoContainmentPolicyAuthorityWitness;
pub use gate::admit_auto_containment_policy_authority;

/// Canonical schema tag for [`AutoContainmentPolicyAdmissionReceipt`].
pub const AUTO_CONTAINMENT_POLICY_RECEIPT_SCHEMA: &str = "molten.authority.ebpf-auto-containment-policy-witness.v1";
/// Required capability ability string for admitting or rotating auto-containment policies.
pub const CONTAINMENT_POLICY_AUTHORITY_ABILITY: &str = "ebpf-auto-containment-policy";
/// Hard SLO ceiling (ms) for mid-stream capability revocation over `molten/observe/1`.
pub const MAX_CONTAINMENT_REVOCATION_SLO_MS: u64 = 100;
/// Maximum byte length of an immutable `/nix/store/...` rescue binary path.
pub const MAX_RESCUE_STORE_PATH_BYTES: usize = 512;

const NIX_STORE_PREFIX: &str = "/nix/store/";

/// Unit-name matching discipline mirroring `molten-service-fsm-core::auto_containment`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum ProtectedRescueUnitMatch {
    Exact(&'static str),
    Prefix(&'static str),
}

/// Compile-time non-overridable protected rescue allowlist rule mirrored in
/// `molten-capability-authority-core` so authority policy admission enforces rescue invariance
/// with zero crate cycles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtectedRescueAllowlistEntry {
    pub rescue_id: &'static str,
    pub unit_match: ProtectedRescueUnitMatch,
    pub cgroup_prefix: &'static str,
    pub required_store_prefix: &'static str,
    pub required_store_binary_suffix: &'static str,
}

/// Compile-time, non-overridable protected rescue allowlist unconditionally exempting
/// `onixos-rescue-iroh`, local serial/TTY consoles, and break-glass local recovery binaries.
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub const PROTECTED_RESCUE_ALLOWLIST: &[ProtectedRescueAllowlistEntry] = &[
    ProtectedRescueAllowlistEntry {
        rescue_id: "onixos-rescue-iroh",
        unit_match: ProtectedRescueUnitMatch::Exact("onixos-rescue-iroh.service"),
        cgroup_prefix: "system.slice/onixos-rescue-iroh.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/onixos-rescue-iroh",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "local-serial-getty",
        unit_match: ProtectedRescueUnitMatch::Prefix("serial-getty@"),
        cgroup_prefix: "system.slice/system-serial\\x2dgetty.slice",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/sbin/agetty",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "local-tty-getty",
        unit_match: ProtectedRescueUnitMatch::Prefix("getty@tty"),
        cgroup_prefix: "system.slice/system-getty.slice",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/sbin/agetty",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "local-emergency-console",
        unit_match: ProtectedRescueUnitMatch::Exact("emergency.service"),
        cgroup_prefix: "system.slice/emergency.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/sh",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "local-rescue-console",
        unit_match: ProtectedRescueUnitMatch::Exact("rescue.service"),
        cgroup_prefix: "system.slice/rescue.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/sh",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "aspen-break-glass-recovery",
        unit_match: ProtectedRescueUnitMatch::Exact("aspen-break-glass-recovery.service"),
        cgroup_prefix: "system.slice/aspen-break-glass-recovery.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/aspen-break-glass-recovery",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "aspen-console-hardware-recovery",
        unit_match: ProtectedRescueUnitMatch::Exact("aspen-console-hardware-recovery.service"),
        cgroup_prefix: "system.slice/aspen-console-hardware-recovery.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/aspen-console-hardware-recovery",
    },
];

/// Generation-pinned immutable `/nix/store/...` rescue binary digest submitted in a policy update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedRescueDigestBinding {
    pub rescue_id: alloc::string::String,
    pub immutable_store_path: alloc::string::String,
    pub binary_digest_ref: alloc::string::String,
}

/// Authority-gated request to admit an eBPF auto-containment policy update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoContainmentPolicyAuthorityRequest {
    pub policy_ref: alloc::string::String,
    pub is_enabled: bool,
    pub forbids_bpf_loader_mutation: bool,
    pub is_override_builtin_rescue_requested: bool,
    pub requested_allowlist_removals: alloc::vec::Vec<alloc::string::String>,
    pub pinned_rescue_digests: alloc::vec::Vec<PinnedRescueDigestBinding>,
    pub revocation_slo_ms: u64,
    pub granted_at_secs: u64,
    pub expires_at_secs: u64,
    pub authority_proofset: crate::credential::tokens::CapabilityProofset,
    pub authority_request: crate::credential::tokens::CapabilityRequest,
}

impl AutoContainmentPolicyAuthorityRequest {
    /// Deterministic canonical `blake3:` digest of the policy update payload bound by hardware
    /// attestation.
    #[must_use]
    pub fn canonical_policy_update_digest_ref(&self) -> alloc::string::String {
        let pins = self
            .pinned_rescue_digests
            .iter()
            .map(|p| {
                molten_preserves_core::build::record("pinned-rescue", alloc::vec![
                    molten_preserves_core::build::string(&p.rescue_id),
                    molten_preserves_core::build::string(&p.immutable_store_path),
                    molten_preserves_core::build::string(&p.binary_digest_ref),
                ])
            })
            .collect();
        let value = molten_preserves_core::build::record("auto-containment-policy-update-v1", alloc::vec![
            molten_preserves_core::build::record("policy-ref", alloc::vec![molten_preserves_core::build::string(
                &self.policy_ref
            )]),
            molten_preserves_core::build::record("enabled", alloc::vec![molten_preserves_core::build::bool_value(
                molten_preserves_core::build::BooleanAtom::from(self.is_enabled)
            )]),
            molten_preserves_core::build::record("forbids-bpf-loader-mutation", alloc::vec![
                molten_preserves_core::build::bool_value(molten_preserves_core::build::BooleanAtom::from(
                    self.forbids_bpf_loader_mutation
                ))
            ]),
            molten_preserves_core::build::record("revocation-slo-ms", alloc::vec![
                molten_preserves_core::build::u64_value(self.revocation_slo_ms)
            ]),
            molten_preserves_core::build::record("granted-at-secs", alloc::vec![
                molten_preserves_core::build::u64_value(self.granted_at_secs)
            ]),
            molten_preserves_core::build::record("expires-at-secs", alloc::vec![
                molten_preserves_core::build::u64_value(self.expires_at_secs)
            ]),
            molten_preserves_core::build::record("pinned-rescue-digests", alloc::vec![
                molten_preserves_core::build::sequence(pins)
            ]),
        ]);
        molten_preserves_core::build::canonical_hash(&value)
    }
}
