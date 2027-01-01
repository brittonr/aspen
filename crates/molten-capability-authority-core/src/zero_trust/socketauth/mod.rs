//! Pure `#![no_std]` local `AF_UNIX` `SO_PEERCRED` / `SO_PEERPIDFD` authority-binding laws
//! (Zero-Trust `t1`).
//!
//! Binds kernel-verified `UID`/`GID`/`cgroup`/`unit`/`socket_generation` observations from
//! [`molten_core::fabric_transport::local_unix_peercred::LocalPeerCredentialObservation`] to
//! explicit capability holder claims admitted via [`crate::credential::tokens::admit_capability`].
//! OS identity alone NEVER grants ambient authority.

mod verify;

pub use verify::admit_local_unix_peer_authority;
pub use verify::validate_local_listener_binding_policy;

/// Canonical schema tag for [`LocalPeerAuthorityReceipt`].
pub const LOCAL_PEER_AUTHORITY_RECEIPT_SCHEMA: &str = "molten.authority.local-unix-peercred-receipt.v1";
/// Maximum admitted `(uid, unit, holder_ref)` bindings per local peer authority policy.
pub const MAX_LOCAL_PEER_HOLDER_BINDINGS: usize = 256;

/// Admitted mapping between a kernel-verified local OS principal (`uid`, optional `gid`,
/// `systemd_unit_ref`) and its explicit capability `holder_ref` + allowed fabric ports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerHolderBinding {
    pub uid: u32,
    pub required_gid: Option<u32>,
    pub systemd_unit_ref: alloc::string::String,
    pub holder_ref: alloc::string::String,
    pub allowed_ports: alloc::vec::Vec<alloc::string::String>,
}

/// Complete authority policy combining transport-level `SO_PEERCRED`/`SO_PEERPIDFD` rules with
/// capability holder bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerAuthorityPolicy {
    pub transport_policy: molten_core::fabric_transport::local_unix_peercred::LocalPeerAdmissionPolicy,
    pub holder_bindings: alloc::vec::Vec<LocalPeerHolderBinding>,
    pub required_policy_refs: alloc::vec::Vec<alloc::string::String>,
}

/// Complete local peer admission input combining kernel observation, capability binding, and
/// explicit [`CapabilityProofset`] + [`CapabilityRequest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerAuthorityRequest {
    pub observation: molten_core::fabric_transport::local_unix_peercred::LocalPeerCredentialObservation,
    pub capability_binding: molten_core::fabric_transport::local_unix_peercred::LocalPeerCapabilityBinding,
    pub proofset: Option<crate::credential::tokens::CapabilityProofset>,
    pub capability_request: Option<crate::credential::tokens::CapabilityRequest>,
}

/// Exact typed denial reasons for local `AF_UNIX` peer authority verification.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LocalPeerAuthorityError {
    TransportPolicyDenied(molten_core::fabric_transport::local_unix_peercred::LocalPeerCredIssue),
    InvalidHolderPolicyBounds,
    InvalidHolderRef,
    HolderBindingNotAdmitted,
    GidNotAdmitted { expected: u32, actual: u32 },
    PortNotAdmittedForHolder,
    AmbientOsIdentityForbidden,
    HolderRefMismatch,
    CapabilityProofRefMismatch,
    RequiredPolicyRefMissing,
    CapabilityProofsetDenied(alloc::vec::Vec<alloc::string::String>),
    AuthorityKernel(crate::denial::AuthorityError),
}

impl From<crate::denial::AuthorityError> for LocalPeerAuthorityError {
    fn from(err: crate::denial::AuthorityError) -> Self {
        Self::AuthorityKernel(err)
    }
}

impl core::fmt::Display for LocalPeerAuthorityError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TransportPolicyDenied(issue) => write!(f, "local AF_UNIX transport policy denied: {}", issue.code()),
            Self::InvalidHolderPolicyBounds => f.write_str("local peer authority holder_bindings bounds invalid"),
            Self::InvalidHolderRef => f.write_str("local peer holder_ref is not a canonical blake3 ref"),
            Self::HolderBindingNotAdmitted => f.write_str("no admitted holder binding matches verified (uid, unit)"),
            Self::GidNotAdmitted { expected, actual } => {
                write!(f, "verified peer gid {actual} does not match admitted gid {expected}")
            }
            Self::PortNotAdmittedForHolder => {
                f.write_str("requested fabric port is not admitted for local peer holder")
            }
            Self::AmbientOsIdentityForbidden => f.write_str(
                "OS peer credentials alone cannot grant ambient authority; explicit capability proofset required",
            ),
            Self::HolderRefMismatch => {
                f.write_str("presented capability holder_ref does not match kernel-verified local peer binding")
            }
            Self::CapabilityProofRefMismatch => {
                f.write_str("capability_binding.capability_proof_ref does not match canonical capability proofset ref")
            }
            Self::RequiredPolicyRefMissing => {
                f.write_str("capability proofset omits required local peer authority policy_ref")
            }
            Self::CapabilityProofsetDenied(diags) => {
                write!(f, "capability proofset denied local peer request: {}", diags.join("; "))
            }
            Self::AuthorityKernel(err) => core::fmt::Display::fmt(err, f),
        }
    }
}

impl core::error::Error for LocalPeerAuthorityError {}

/// Non-constructible proof witness proving a local `AF_UNIX` peer passed BOTH kernel
/// `SO_PEERCRED`/`SO_PEERPIDFD` provenance checks AND explicit capability proofset admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedLocalPeerSessionWitness {
    pub(super) verified_uid: u32,
    pub(super) verified_gid: u32,
    pub(super) cgroup_class_ref: alloc::string::String,
    pub(super) systemd_unit_ref: alloc::string::String,
    pub(super) socket_generation: u64,
    pub(super) auth_mechanism: molten_core::fabric_transport::local_unix_peercred::LocalPeerAuthMechanism,
    pub(super) holder_ref: alloc::string::String,
    pub(super) requested_port: alloc::string::String,
    pub(super) capability_proof_ref: alloc::string::String,
    pub(super) receipt_ref: alloc::string::String,
}

impl VerifiedLocalPeerSessionWitness {
    #[must_use]
    pub const fn verified_uid(&self) -> u32 {
        self.verified_uid
    }

    #[must_use]
    pub const fn verified_gid(&self) -> u32 {
        self.verified_gid
    }

    #[must_use]
    pub fn cgroup_class_ref(&self) -> &str {
        &self.cgroup_class_ref
    }

    #[must_use]
    pub fn systemd_unit_ref(&self) -> &str {
        &self.systemd_unit_ref
    }

    #[must_use]
    pub const fn socket_generation(&self) -> u64 {
        self.socket_generation
    }

    #[must_use]
    pub const fn auth_mechanism(&self) -> molten_core::fabric_transport::local_unix_peercred::LocalPeerAuthMechanism {
        self.auth_mechanism
    }

    #[must_use]
    pub fn holder_ref(&self) -> &str {
        &self.holder_ref
    }

    #[must_use]
    pub fn requested_port(&self) -> &str {
        &self.requested_port
    }

    #[must_use]
    pub fn capability_proof_ref(&self) -> &str {
        &self.capability_proof_ref
    }

    #[must_use]
    pub fn receipt_ref(&self) -> &str {
        &self.receipt_ref
    }
}

/// Canonical redacted Preserves receipt emitted upon verified local `AF_UNIX` peer admission.
///
/// Never exposes raw file descriptors (`pidfd`) or ambient host filesystem paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPeerAuthorityReceipt {
    pub schema: alloc::string::String,
    pub profile_id: alloc::string::String,
    pub verified_uid: u32,
    pub verified_gid: u32,
    pub cgroup_class_ref: alloc::string::String,
    pub systemd_unit_ref: alloc::string::String,
    pub socket_generation: u64,
    pub holder_ref: alloc::string::String,
    pub requested_port: alloc::string::String,
    pub capability_proof_ref: alloc::string::String,
    pub capability_admission_receipt_ref: alloc::string::String,
    pub non_claims: alloc::vec::Vec<molten_core::fabric_transport::local_unix_peercred::LocalPeerCredNonClaim>,
    pub value: molten_preserves_core::model::PackedValue,
    pub receipt_ref: alloc::string::String,
}
