//! Data types and non-constructible witness for `<= 15m` ephemeral capability leases (`t3`).

/// Untrusted request for an ephemeral `<= 15m` hardware-attested Aspen capability lease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EphemeralLeaseRequest {
    pub principal_ref: alloc::string::String,
    pub holder_ref: alloc::string::String,
    pub revocation_ref: alloc::string::String,
    pub scope: alloc::string::String,
    pub ability: alloc::string::String,
    pub requested_ttl_secs: u64,
    pub is_standing_credential: bool,
    pub now_secs: u64,
}

impl EphemeralLeaseRequest {
    /// Deterministic canonical `blake3:` digest over the lease request parameters bound by
    /// hardware attestation.
    #[must_use]
    pub fn canonical_digest_ref(&self) -> alloc::string::String {
        let value = molten_preserves_core::build::record("ephemeral-capability-lease-request-v1", alloc::vec![
            molten_preserves_core::build::record("principal-ref", alloc::vec![molten_preserves_core::build::string(
                &self.principal_ref
            )]),
            molten_preserves_core::build::record("holder-ref", alloc::vec![molten_preserves_core::build::string(
                &self.holder_ref
            )]),
            molten_preserves_core::build::record("revocation-ref", alloc::vec![molten_preserves_core::build::string(
                &self.revocation_ref
            )]),
            molten_preserves_core::build::record("scope", alloc::vec![molten_preserves_core::build::string(
                &self.scope
            )]),
            molten_preserves_core::build::record("ability", alloc::vec![molten_preserves_core::build::string(
                &self.ability
            )]),
            molten_preserves_core::build::record("requested-ttl-secs", alloc::vec![
                molten_preserves_core::build::u64_value(self.requested_ttl_secs)
            ]),
            molten_preserves_core::build::record("standing", alloc::vec![molten_preserves_core::build::bool_value(
                molten_preserves_core::build::BooleanAtom::from(self.is_standing_credential)
            )]),
        ]);
        let digest = molten_preserves_core::build::canonical_hash(&value);
        debug_assert!(!digest.is_empty());
        debug_assert!(digest.starts_with("blake3:"));
        digest
    }
}

/// Exact typed fail-closed denial reasons for ephemeral capability lease admission (`t3`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EphemeralLeaseError {
    StandingCredentialForbidden,
    ZeroTtlForbidden,
    TtlExceedsFifteenMinuteCeiling { requested_secs: u64, max_secs: u64 },
    ExpiryTimestampOverflow,
    InvalidContentRef(&'static str),
    EmptyField(&'static str),
    MissingHardwareAttestationWitness,
    AttestationDigestMismatch,
    AttestationStaleOrFuture,
    LeaseOrPrincipalRevoked,
}

impl core::fmt::Display for EphemeralLeaseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::StandingCredentialForbidden => {
                f.write_str("standing credentials are forbidden under zero-trust ephemeral lease policy")
            }
            Self::ZeroTtlForbidden => f.write_str("ephemeral capability lease TTL must be >= 1s"),
            Self::TtlExceedsFifteenMinuteCeiling {
                requested_secs,
                max_secs,
            } => {
                write!(f, "ephemeral capability lease TTL {requested_secs}s exceeds hard <= {max_secs}s (15m) ceiling")
            }
            Self::ExpiryTimestampOverflow => f.write_str("ephemeral capability lease expiry timestamp overflow"),
            Self::InvalidContentRef(field) => write!(f, "invalid canonical blake3 ref for {field}"),
            Self::EmptyField(field) => write!(f, "ephemeral lease field `{field}` must not be empty"),
            Self::MissingHardwareAttestationWitness => {
                f.write_str("ephemeral capability lease requires a verified hardware attestation witness")
            }
            Self::AttestationDigestMismatch => {
                f.write_str("hardware attestation witness request digest does not match ephemeral lease request")
            }
            Self::AttestationStaleOrFuture => {
                f.write_str("hardware attestation witness is stale or future-dated at current time")
            }
            Self::LeaseOrPrincipalRevoked => {
                f.write_str("ephemeral lease principal, holder, or revocation_ref is already revoked")
            }
        }
    }
}

impl core::error::Error for EphemeralLeaseError {}

/// Non-constructible admitted ephemeral capability lease witness bound to a verified hardware root
/// and finite `<= 900s` expiry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedEphemeralLease {
    pub(super) lease_ref: alloc::string::String,
    pub(super) principal_ref: alloc::string::String,
    pub(super) holder_ref: alloc::string::String,
    pub(super) revocation_ref: alloc::string::String,
    pub(super) scope: alloc::string::String,
    pub(super) ability: alloc::string::String,
    pub(super) issued_at_secs: u64,
    pub(super) expires_at_secs: u64,
    pub(super) attestation_root: crate::zero_trust::attestation::HardwareAttestationRootKind,
    pub(super) attestation_digest_ref: alloc::string::String,
}

impl AdmittedEphemeralLease {
    #[must_use]
    pub fn lease_ref(&self) -> &str {
        &self.lease_ref
    }

    #[must_use]
    pub fn principal_ref(&self) -> &str {
        &self.principal_ref
    }

    #[must_use]
    pub fn holder_ref(&self) -> &str {
        &self.holder_ref
    }

    #[must_use]
    pub fn revocation_ref(&self) -> &str {
        &self.revocation_ref
    }

    #[must_use]
    pub fn scope(&self) -> &str {
        &self.scope
    }

    #[must_use]
    pub fn ability(&self) -> &str {
        &self.ability
    }

    #[must_use]
    pub const fn issued_at_secs(&self) -> u64 {
        self.issued_at_secs
    }

    #[must_use]
    pub const fn expires_at_secs(&self) -> u64 {
        self.expires_at_secs
    }

    #[must_use]
    pub const fn attestation_root(&self) -> crate::zero_trust::attestation::HardwareAttestationRootKind {
        self.attestation_root
    }

    #[must_use]
    pub fn attestation_digest_ref(&self) -> &str {
        &self.attestation_digest_ref
    }
}

/// Canonical redacted Preserves receipt emitted upon ephemeral capability lease admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EphemeralLeaseAdmissionReceipt {
    pub schema: alloc::string::String,
    pub lease_ref: alloc::string::String,
    pub principal_ref: alloc::string::String,
    pub holder_ref: alloc::string::String,
    pub revocation_ref: alloc::string::String,
    pub ttl_secs: u64,
    pub expires_at_secs: u64,
    pub attestation_root: crate::zero_trust::attestation::HardwareAttestationRootKind,
    pub attestation_digest_ref: alloc::string::String,
    pub value: molten_preserves_core::model::PackedValue,
    pub receipt_ref: alloc::string::String,
}
