//! Pure `#![no_std]` kernel-authenticated local `AF_UNIX` (`SO_PEERCRED` / `SO_PEERPIDFD`)
//! transport profile descriptors, observation validation, and admission laws.
//!
//! Zero `std::os::unix`, zero raw file descriptors, zero sockets, zero filesystem I/O, and zero
//! ambient clocks. Consistent with Aspen's identity-separation contract, kernel peer credentials
//! authenticate local transport provenance and block SSRF, DNS-rebinding, and cross-UID
//! impersonation, but NEVER substitute for explicit scoped capability authorization.

#[path = "rules.rs"]
mod rules;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;

pub use rules::*;

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod constants {
    /// Canonical local authenticated `AF_UNIX` transport profile identifier.
    pub const LOCAL_UNIX_PEERCRED_PROFILE: &str = "molten.fabric.local-unix-peercred.v1";
    /// Canonical schema tag for [`LocalPeerCredentialObservation`].
    pub const LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA: &str = "molten.fabric.local-unix-peercred-observation.v1";
    /// Canonical schema tag for redacted [`LocalPeerAdmissionReceipt`] records.
    pub const LOCAL_UNIX_PEERCRED_RECEIPT_SCHEMA: &str = "molten.fabric.local-unix-peercred-receipt.v1";
    /// Maximum byte length of canonical text fields in local peer observations and policies.
    pub const MAX_LOCAL_PEER_TEXT_BYTES: u64 = 256;
    /// Maximum number of admitted UIDs, cgroup prefixes, or systemd units in one policy.
    pub const MAX_LOCAL_PEER_POLICY_ENTRIES: u64 = 256;
}

const LOCAL_PEER_RECEIPT_DOMAIN: &[u8] = b"molten.fabric.local-unix-peercred-receipt.v1\0";

/// Kernel peer authentication mechanism observed at `accept()` time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum LocalPeerAuthMechanism {
    SoPeerCredOnly,
    SoPeerCredAndPidfd,
}

impl LocalPeerAuthMechanism {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SoPeerCredOnly => "so-peercred-only",
            Self::SoPeerCredAndPidfd => "so-peercred-and-pidfd",
        }
    }
}

/// Enforcement phase for local Aspen fabric transport binding and peer admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum LocalTransportEnforcementMode {
    Audit,
    Enforce,
}

impl LocalTransportEnforcementMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Audit => "audit",
            Self::Enforce => "enforce",
        }
    }
}

/// Local listener binding class evaluated against [`LocalTransportEnforcementMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum LocalListenerBindingKind {
    AfUnixPeerCred,
    LoopbackHttpLegacy,
}

impl LocalListenerBindingKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AfUnixPeerCred => "af-unix-peercred",
            Self::LoopbackHttpLegacy => "loopback-http-legacy",
        }
    }
}

/// Immutable, redacted in-memory peer credential observation projected from Linux `SO_PEERCRED`
/// and race-free `SO_PEERPIDFD` at `accept()` time.
///
/// Never carries raw file descriptors (`pidfd`) or ambient host filesystem paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerCredentialObservation {
    pub schema: String,
    pub uid: u32,
    pub gid: u32,
    pub pid: u32,
    pub cgroup_class_ref: String,
    pub systemd_unit_ref: String,
    pub socket_generation: u64,
    pub auth_mechanism: LocalPeerAuthMechanism,
    pub is_pidfd_verified: bool,
}

/// Pure admission policy for local `AF_UNIX` peer provenance verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerAdmissionPolicy {
    pub profile_id: String,
    pub allowed_uids: Vec<u32>,
    pub allowed_cgroup_prefixes: Vec<String>,
    pub allowed_units: Vec<String>,
    pub expected_socket_generation: u64,
    pub requires_pidfd_verification: bool,
    pub enforcement_mode: LocalTransportEnforcementMode,
}

/// Scoped capability binding paired with a local `AF_UNIX` connection.
///
/// Enforces Aspen's identity-separation law: OS peer credentials alone never grant ambient
/// authority; a canonical scoped capability proofset bound to the verified holder is mandatory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerCapabilityBinding {
    pub capability_proof_ref: String,
    pub holder_uid: u32,
    pub holder_unit_ref: String,
    pub requested_port: String,
}

/// Typed fail-closed denial reasons for `molten.fabric.local-unix-peercred.v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum LocalPeerCredIssue {
    InvalidProfile,
    InvalidPolicyBounds,
    InvalidObservationSchema,
    InvalidObservationPid,
    InvalidCgroupClass,
    InvalidSystemdUnit,
    InvalidSocketGeneration,
    LoopbackHttpForbiddenInEnforce,
    MissingPidfdVerification,
    UidNotAdmitted,
    CgroupNotAdmitted,
    UnitNotAdmitted,
    StaleSocketGeneration,
    MissingCapabilityProof,
    CapabilityHolderUidMismatch,
    CapabilityHolderUnitMismatch,
    InvalidRequestedPort,
}

impl LocalPeerCredIssue {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidProfile => "local-unix-peercred-invalid-profile",
            Self::InvalidPolicyBounds => "local-unix-peercred-invalid-policy-bounds",
            Self::InvalidObservationSchema => "local-unix-peercred-invalid-observation-schema",
            Self::InvalidObservationPid => "local-unix-peercred-invalid-pid",
            Self::InvalidCgroupClass => "local-unix-peercred-invalid-cgroup-class",
            Self::InvalidSystemdUnit => "local-unix-peercred-invalid-systemd-unit",
            Self::InvalidSocketGeneration => "local-unix-peercred-invalid-socket-generation",
            Self::LoopbackHttpForbiddenInEnforce => "local-unix-peercred-loopback-http-forbidden",
            Self::MissingPidfdVerification => "local-unix-peercred-missing-pidfd-verification",
            Self::UidNotAdmitted => "local-unix-peercred-uid-not-admitted",
            Self::CgroupNotAdmitted => "local-unix-peercred-cgroup-not-admitted",
            Self::UnitNotAdmitted => "local-unix-peercred-unit-not-admitted",
            Self::StaleSocketGeneration => "local-unix-peercred-stale-socket-generation",
            Self::MissingCapabilityProof => "local-unix-peercred-missing-capability-proof",
            Self::CapabilityHolderUidMismatch => "local-unix-peercred-holder-uid-mismatch",
            Self::CapabilityHolderUnitMismatch => "local-unix-peercred-holder-unit-mismatch",
            Self::InvalidRequestedPort => "local-unix-peercred-invalid-requested-port",
        }
    }
}

/// Canonical redacted receipt emitted when local `AF_UNIX` peer provenance and capability
/// binding pass admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerAdmissionReceipt {
    pub schema: String,
    pub profile_id: String,
    pub verified_uid: u32,
    pub verified_gid: u32,
    pub cgroup_class_ref: String,
    pub systemd_unit_ref: String,
    pub socket_generation: u64,
    pub auth_mechanism: LocalPeerAuthMechanism,
    pub requested_port: String,
    pub capability_proof_ref: String,
    pub receipt_ref: String,
}

/// Explicit non-claims preserved by `molten.fabric.local-unix-peercred.v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocalPeerCredNonClaim {
    OsIdentityNeverGrantsAmbientAuthority,
    NoRawFileDescriptorOrHostPathExposure,
    NoNetworkReachabilityClaim,
}

/// Complete non-claim set enforced for local `AF_UNIX` peer credential transport.
pub const LOCAL_PEER_CRED_NON_CLAIMS: [LocalPeerCredNonClaim; 3] = [
    LocalPeerCredNonClaim::OsIdentityNeverGrantsAmbientAuthority,
    LocalPeerCredNonClaim::NoRawFileDescriptorOrHostPathExposure,
    LocalPeerCredNonClaim::NoNetworkReachabilityClaim,
];

pub use constants::*;
