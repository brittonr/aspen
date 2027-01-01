//! Error variants for auto-containment policy authority admission.

/// Exact typed denial reasons for [`super::admit_auto_containment_policy_authority`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ContainmentAuthorityWitnessError {
    InvalidPolicyRef,
    BpfLoaderMutationForbidden,
    ProtectedRescueInvariantViolation,
    InvalidRevocationSlo,
    DuplicatePinnedRescueEntry,
    UnknownOrInvalidPinnedRescueDigest,
    MissingPinnedRescueEntry(&'static str),
    InvalidAuthorityGrantWindow,
    AuthorityGrantTtlExceedsCeiling,
    WrongCapabilityAbility,
    CapabilityProofsetDenied(alloc::vec::Vec<alloc::string::String>),
    MissingHardwareAttestationWitness,
    HardwareAttestationDigestMismatch,
    HardwareAttestationStaleOrFuture,
    AuthorityKernel(crate::denial::AuthorityError),
}

impl From<crate::denial::AuthorityError> for ContainmentAuthorityWitnessError {
    fn from(err: crate::denial::AuthorityError) -> Self {
        Self::AuthorityKernel(err)
    }
}

impl core::fmt::Display for ContainmentAuthorityWitnessError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidPolicyRef => f.write_str("policy_ref must be a canonical blake3 ref"),
            Self::BpfLoaderMutationForbidden => {
                f.write_str("auto-containment policy must preserve forbids_bpf_loader_mutation=true")
            }
            Self::ProtectedRescueInvariantViolation => {
                f.write_str("runtime policy update cannot override, weaken, or strip PROTECTED_RESCUE_ALLOWLIST")
            }
            Self::InvalidRevocationSlo => f.write_str("revocation_slo_ms must be within 1..=100ms"),
            Self::DuplicatePinnedRescueEntry => f.write_str("duplicate rescue_id in pinned_rescue_digests"),
            Self::UnknownOrInvalidPinnedRescueDigest => f.write_str("unknown rescue_id or invalid binary_digest_ref"),
            Self::MissingPinnedRescueEntry(id) => {
                write!(f, "missing immutable /nix/store pinned digest for protected rescue entry `{id}`")
            }
            Self::InvalidAuthorityGrantWindow => f.write_str("auto-containment authority grant window is invalid"),
            Self::AuthorityGrantTtlExceedsCeiling => {
                f.write_str("auto-containment authority grant TTL exceeds <= 900s ephemeral ceiling")
            }
            Self::WrongCapabilityAbility => {
                f.write_str("authority_request.ability must equal `ebpf-auto-containment-policy`")
            }
            Self::CapabilityProofsetDenied(diags) => {
                write!(f, "capability proofset denied auto-containment policy admission: {}", diags.join("; "))
            }
            Self::MissingHardwareAttestationWitness => {
                f.write_str("auto-containment policy admission requires a verified hardware attestation witness")
            }
            Self::HardwareAttestationDigestMismatch => {
                f.write_str("hardware attestation witness does not match policy update digest")
            }
            Self::HardwareAttestationStaleOrFuture => {
                f.write_str("hardware attestation witness is stale or future-dated")
            }
            Self::AuthorityKernel(err) => core::fmt::Display::fmt(err, f),
        }
    }
}

impl core::error::Error for ContainmentAuthorityWitnessError {}
