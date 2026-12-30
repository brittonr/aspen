//! Pure `#![no_std]` ephemeral hardware-attested capability lease admission (`<= 15m` / `900s`
//! TTL ceiling, Zero-Trust `t3`) plus `2-of-4` threshold root quorum and offline Break-Glass Local
//! Recovery drill witnesses (`t6`).

/// Canonical schema tag for [`EphemeralLeaseAdmissionReceipt`].
pub const EPHEMERAL_LEASE_ADMISSION_RECEIPT_SCHEMA: &str = "molten.authority.ephemeral-lease-admission-receipt.v1";
/// Canonical schema tag for [`VerifiedThresholdQuorumWitness`] digest preimages.
pub const THRESHOLD_QUORUM_WITNESS_SCHEMA: &str = "molten.authority.threshold-quorum-witness.v1";
/// Canonical schema tag for [`VerifiedBreakGlassDrillWitness`] digest preimages.
pub const BREAK_GLASS_DRILL_WITNESS_SCHEMA: &str = "molten.authority.break-glass-drill-witness.v1";
/// Maximum age (seconds) for a verified Break-Glass drill receipt when evaluated for rollout.
pub const MAX_BREAK_GLASS_DRILL_AGE_SECS: u64 = 604_800;

/// Untrusted request for an ephemeral `<= 15m` hardware-attested Aspen capability lease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EphemeralCapabilityLeaseRequest {
    pub principal_ref: alloc::string::String,
    pub holder_ref: alloc::string::String,
    pub revocation_ref: alloc::string::String,
    pub scope: alloc::string::String,
    pub ability: alloc::string::String,
    pub requested_ttl_secs: u64,
    pub is_standing_credential: bool,
    pub now_secs: u64,
}

impl EphemeralCapabilityLeaseRequest {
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
                self.is_standing_credential
            )]),
        ]);
        molten_preserves_core::build::canonical_hash(&value)
    }
}

/// Exact typed fail-closed denial reasons for ephemeral capability lease admission (`t3`).
#[derive(Debug, Clone, PartialEq, Eq)]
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
pub struct AdmittedEphemeralCapabilityLease {
    lease_ref: alloc::string::String,
    principal_ref: alloc::string::String,
    holder_ref: alloc::string::String,
    revocation_ref: alloc::string::String,
    scope: alloc::string::String,
    ability: alloc::string::String,
    issued_at_secs: u64,
    expires_at_secs: u64,
    attestation_root: super::attestation::HardwareAttestationRootKind,
    attestation_digest_ref: alloc::string::String,
}

impl AdmittedEphemeralCapabilityLease {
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
    pub const fn attestation_root(&self) -> super::attestation::HardwareAttestationRootKind {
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
    pub attestation_root: super::attestation::HardwareAttestationRootKind,
    pub attestation_digest_ref: alloc::string::String,
    pub value: molten_preserves_core::model::PackedValue,
    pub receipt_ref: alloc::string::String,
}

/// Admits an ephemeral Aspen capability lease fail-closed (`<= 900s` TTL, zero standing
/// credentials, non-constructible [`VerifiedHardwareAttestationWitness`] bound to the request
/// digest).
// r[impl molten.authority.ephemeral_hardware_attested_leases]
pub fn admit_ephemeral_capability_lease(
    request: &EphemeralCapabilityLeaseRequest,
    attestation: Option<&super::attestation::VerifiedHardwareAttestationWitness>,
    active_revocations: &[alloc::string::String],
) -> core::result::Result<(AdmittedEphemeralCapabilityLease, EphemeralLeaseAdmissionReceipt), EphemeralLeaseError> {
    if request.is_standing_credential {
        return Err(EphemeralLeaseError::StandingCredentialForbidden);
    }
    if request.requested_ttl_secs == 0 {
        return Err(EphemeralLeaseError::ZeroTtlForbidden);
    }
    if request.requested_ttl_secs > super::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS {
        return Err(EphemeralLeaseError::TtlExceedsFifteenMinuteCeiling {
            requested_secs: request.requested_ttl_secs,
            max_secs: super::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS,
        });
    }
    if molten_preserves_core::identity::validate_ref(&request.principal_ref).is_err() {
        return Err(EphemeralLeaseError::InvalidContentRef("principal_ref"));
    }
    if molten_preserves_core::identity::validate_ref(&request.holder_ref).is_err() {
        return Err(EphemeralLeaseError::InvalidContentRef("holder_ref"));
    }
    if molten_preserves_core::identity::validate_ref(&request.revocation_ref).is_err() {
        return Err(EphemeralLeaseError::InvalidContentRef("revocation_ref"));
    }
    if request.scope.trim().is_empty() {
        return Err(EphemeralLeaseError::EmptyField("scope"));
    }
    if request.ability.trim().is_empty() {
        return Err(EphemeralLeaseError::EmptyField("ability"));
    }
    if active_revocations.contains(&request.principal_ref)
        || active_revocations.contains(&request.holder_ref)
        || active_revocations.contains(&request.revocation_ref)
    {
        return Err(EphemeralLeaseError::LeaseOrPrincipalRevoked);
    }

    let Some(witness) = attestation else {
        return Err(EphemeralLeaseError::MissingHardwareAttestationWitness);
    };
    let expected_digest = request.canonical_digest_ref();
    if !witness.matches_request_digest(&expected_digest) {
        return Err(EphemeralLeaseError::AttestationDigestMismatch);
    }
    if !witness.is_fresh_at(request.now_secs) {
        return Err(EphemeralLeaseError::AttestationStaleOrFuture);
    }

    let expires_at_secs = request
        .now_secs
        .checked_add(request.requested_ttl_secs)
        .ok_or(EphemeralLeaseError::ExpiryTimestampOverflow)?;

    let lease_value = molten_preserves_core::build::record("admitted-ephemeral-capability-lease-v1", alloc::vec![
        molten_preserves_core::build::string(EPHEMERAL_LEASE_ADMISSION_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("principal-ref", alloc::vec![molten_preserves_core::build::string(
            &request.principal_ref
        )]),
        molten_preserves_core::build::record("holder-ref", alloc::vec![molten_preserves_core::build::string(
            &request.holder_ref
        )]),
        molten_preserves_core::build::record("revocation-ref", alloc::vec![molten_preserves_core::build::string(
            &request.revocation_ref
        )]),
        molten_preserves_core::build::record("scope", alloc::vec![molten_preserves_core::build::string(
            &request.scope
        )]),
        molten_preserves_core::build::record("ability", alloc::vec![molten_preserves_core::build::string(
            &request.ability
        )]),
        molten_preserves_core::build::record("issued-at-secs", alloc::vec![molten_preserves_core::build::u64_value(
            request.now_secs
        )]),
        molten_preserves_core::build::record("expires-at-secs", alloc::vec![molten_preserves_core::build::u64_value(
            expires_at_secs
        )]),
        molten_preserves_core::build::record("attestation-root", alloc::vec![molten_preserves_core::build::string(
            witness.root_kind().as_str()
        )]),
        molten_preserves_core::build::record("attestation-digest-ref", alloc::vec![
            molten_preserves_core::build::string(witness.attestation_digest_ref())
        ]),
    ]);
    let lease_ref = molten_preserves_core::build::canonical_hash(&lease_value);

    let lease = AdmittedEphemeralCapabilityLease {
        lease_ref: lease_ref.clone(),
        principal_ref: request.principal_ref.clone(),
        holder_ref: request.holder_ref.clone(),
        revocation_ref: request.revocation_ref.clone(),
        scope: request.scope.clone(),
        ability: request.ability.clone(),
        issued_at_secs: request.now_secs,
        expires_at_secs,
        attestation_root: witness.root_kind(),
        attestation_digest_ref: alloc::string::String::from(witness.attestation_digest_ref()),
    };
    let receipt = EphemeralLeaseAdmissionReceipt {
        schema: alloc::string::String::from(EPHEMERAL_LEASE_ADMISSION_RECEIPT_SCHEMA),
        lease_ref: lease_ref.clone(),
        principal_ref: request.principal_ref.clone(),
        holder_ref: request.holder_ref.clone(),
        revocation_ref: request.revocation_ref.clone(),
        ttl_secs: request.requested_ttl_secs,
        expires_at_secs,
        attestation_root: witness.root_kind(),
        attestation_digest_ref: alloc::string::String::from(witness.attestation_digest_ref()),
        value: lease_value,
        receipt_ref: lease_ref,
    };
    Ok((lease, receipt))
}

/// Four primary `2-of-4` root custody domains plus optional secondary mobile approver (`t6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RootCustodyDomain {
    /// Shard 1: Primary pocket anchor (iPhone Apple Secure Enclave + Face ID).
    IphoneSecureEnclaveFaceId,
    /// Shard 2: Mac Pro Apple Silicon Secure Enclave.
    MacProAppleSiliconSecureEnclave,
    /// Shard 3: Physical FIDO2 / YubiKey PIV.
    PhysicalFido2YubiKey,
    /// Shard 4: Offline metal / paper recovery shard.
    OfflineMetalPaperRecoveryShard,
    /// Optional secondary mobile approver (never displaces Shard 1 as primary pocket anchor).
    AndroidStrongBoxSecondary,
}

impl RootCustodyDomain {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IphoneSecureEnclaveFaceId => "iphone-secure-enclave-faceid",
            Self::MacProAppleSiliconSecureEnclave => "mac-pro-apple-silicon-secure-enclave",
            Self::PhysicalFido2YubiKey => "physical-fido2-yubikey",
            Self::OfflineMetalPaperRecoveryShard => "offline-metal-paper-recovery-shard",
            Self::AndroidStrongBoxSecondary => "android-strongbox-secondary",
        }
    }

    #[must_use]
    pub const fn is_primary_slot(self) -> bool {
        !matches!(self, Self::AndroidStrongBoxSecondary)
    }
}

/// Root authority action governed by `2-of-4` FROST / threshold custody.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThresholdRootAction {
    TrustAnchorRotation,
    RootPolicyRotation,
    RolloutAuditWaiver,
    RolloutEmergencyRollback,
}

impl ThresholdRootAction {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TrustAnchorRotation => "trust-anchor-rotation",
            Self::RootPolicyRotation => "root-policy-rotation",
            Self::RolloutAuditWaiver => "rollout-audit-waiver",
            Self::RolloutEmergencyRollback => "rollout-emergency-rollback",
        }
    }
}

/// Untrusted `2-of-4` threshold quorum approval claim verified via
/// [`ThresholdApprovalVerifierPort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThresholdRootApprovalClaim {
    pub action: ThresholdRootAction,
    pub cohort_id: alloc::string::String,
    pub target_generation: u64,
    pub primary_pocket_anchor: RootCustodyDomain,
    pub participating_domains: alloc::vec::Vec<RootCustodyDomain>,
    pub quorum_receipt_ref: alloc::string::String,
    pub recorded_at_secs: u64,
}

/// Untrusted offline Break-Glass Local Recovery drill receipt claim verified via
/// [`BreakGlassDrillVerifierPort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakGlassDrillReceiptClaim {
    pub node_id: alloc::string::String,
    pub cohort_id: alloc::string::String,
    pub target_generation: u64,
    pub receipt_ref: alloc::string::String,
    pub capability_ref: alloc::string::String,
    pub recovery_method: alloc::string::String,
    pub ttl_secs: u64,
    pub is_delegable: bool,
    pub requires_network: bool,
    pub requires_raft_quorum: bool,
    pub mandatory_kek_rotation_required: bool,
    pub recorded_at_secs: u64,
}

/// Exact typed errors for `t6` threshold quorum and break-glass drill witness admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThresholdWitnessError {
    UnwiredThresholdVerifier,
    UnwiredBreakGlassDrillVerifier,
    InvalidCohortOrNodeId,
    InvalidGeneration,
    InvalidContentRef(&'static str),
    PrimaryPocketAnchorDisplaced,
    InsufficientThresholdQuorum,
    DuplicateCustodyDomain,
    BreakGlassViolatesOfflineInvariant,
    BreakGlassDelegationForbidden,
    BreakGlassTtlExceedsCeiling,
    BreakGlassRotationRequired,
    ReceiptInFutureOrExpired,
    VerifierDenied(alloc::string::String),
}

impl core::fmt::Display for ThresholdWitnessError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnwiredThresholdVerifier => f.write_str("threshold quorum verifier port is not wired (fail-closed)"),
            Self::UnwiredBreakGlassDrillVerifier => {
                f.write_str("break-glass drill verifier port is not wired (fail-closed)")
            }
            Self::InvalidCohortOrNodeId => f.write_str("invalid cohort_id or node_id"),
            Self::InvalidGeneration => f.write_str("target_generation must be >= 1"),
            Self::InvalidContentRef(field) => write!(f, "invalid canonical blake3 ref for {field}"),
            Self::PrimaryPocketAnchorDisplaced => {
                f.write_str("Shard 1 primary pocket anchor must remain IphoneSecureEnclaveFaceId")
            }
            Self::InsufficientThresholdQuorum => {
                f.write_str("threshold root action requires at least 2 distinct domains")
            }
            Self::DuplicateCustodyDomain => f.write_str("duplicate custody domain in threshold quorum claim"),
            Self::BreakGlassViolatesOfflineInvariant => f.write_str(
                "break-glass drill receipt must satisfy requires_network=false and requires_raft_quorum=false",
            ),
            Self::BreakGlassDelegationForbidden => {
                f.write_str("break-glass local recovery capability must be non-delegable")
            }
            Self::BreakGlassTtlExceedsCeiling => f.write_str("break-glass local recovery TTL must be 1..=900s"),
            Self::BreakGlassRotationRequired => {
                f.write_str("break-glass drill receipt must record mandatory_kek_rotation_required=true")
            }
            Self::ReceiptInFutureOrExpired => {
                f.write_str("threshold or break-glass receipt timestamp is future or expired")
            }
            Self::VerifierDenied(msg) => write!(f, "cryptographic verifier denied receipt: {msg}"),
        }
    }
}

impl core::error::Error for ThresholdWitnessError {}

/// Verification port bridging `molten-vault-core` FROST/threshold quorum receipts into
/// `molten-capability-authority-core`.
pub trait ThresholdApprovalVerifierPort {
    fn is_threshold_verifier_wired(&self) -> bool;

    fn verify_threshold_quorum(
        &self,
        claim: &ThresholdRootApprovalClaim,
        now_secs: u64,
    ) -> core::result::Result<(), ThresholdWitnessError>;
}

/// Fail-closed default [`ThresholdApprovalVerifierPort`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredThresholdApprovalVerifier;

impl ThresholdApprovalVerifierPort for UnwiredThresholdApprovalVerifier {
    fn is_threshold_verifier_wired(&self) -> bool {
        false
    }

    fn verify_threshold_quorum(
        &self,
        _claim: &ThresholdRootApprovalClaim,
        _now_secs: u64,
    ) -> core::result::Result<(), ThresholdWitnessError> {
        Err(ThresholdWitnessError::UnwiredThresholdVerifier)
    }
}

/// Verification port bridging tamper-evident `molten-vault-core` Break-Glass Local Recovery drill
/// receipts into `molten-capability-authority-core`.
pub trait BreakGlassDrillVerifierPort {
    fn is_break_glass_verifier_wired(&self) -> bool;

    fn verify_break_glass_drill(
        &self,
        claim: &BreakGlassDrillReceiptClaim,
        now_secs: u64,
    ) -> core::result::Result<(), ThresholdWitnessError>;
}

/// Fail-closed default [`BreakGlassDrillVerifierPort`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredBreakGlassDrillVerifier;

impl BreakGlassDrillVerifierPort for UnwiredBreakGlassDrillVerifier {
    fn is_break_glass_verifier_wired(&self) -> bool {
        false
    }

    fn verify_break_glass_drill(
        &self,
        _claim: &BreakGlassDrillReceiptClaim,
        _now_secs: u64,
    ) -> core::result::Result<(), ThresholdWitnessError> {
        Err(ThresholdWitnessError::UnwiredBreakGlassDrillVerifier)
    }
}

/// Non-constructible proof witness proving a `2-of-4` threshold quorum approved `action`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedThresholdQuorumWitness {
    action: ThresholdRootAction,
    cohort_id: alloc::string::String,
    target_generation: u64,
    participating_domains: alloc::vec::Vec<RootCustodyDomain>,
    quorum_receipt_ref: alloc::string::String,
    recorded_at_secs: u64,
    witness_ref: alloc::string::String,
}

impl VerifiedThresholdQuorumWitness {
    #[must_use]
    pub const fn action(&self) -> ThresholdRootAction {
        self.action
    }

    #[must_use]
    pub fn cohort_id(&self) -> &str {
        &self.cohort_id
    }

    #[must_use]
    pub const fn target_generation(&self) -> u64 {
        self.target_generation
    }

    #[must_use]
    pub fn participating_domains(&self) -> &[RootCustodyDomain] {
        &self.participating_domains
    }

    #[must_use]
    pub fn quorum_receipt_ref(&self) -> &str {
        &self.quorum_receipt_ref
    }

    #[must_use]
    pub const fn recorded_at_secs(&self) -> u64 {
        self.recorded_at_secs
    }

    #[must_use]
    pub fn witness_ref(&self) -> &str {
        &self.witness_ref
    }
}

/// Non-constructible proof witness proving a fresh zero-network, zero-Raft Break-Glass Local
/// Recovery drill succeeded for `target_generation`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedBreakGlassDrillWitness {
    node_id: alloc::string::String,
    cohort_id: alloc::string::String,
    target_generation: u64,
    receipt_ref: alloc::string::String,
    capability_ref: alloc::string::String,
    recorded_at_secs: u64,
    witness_ref: alloc::string::String,
}

impl VerifiedBreakGlassDrillWitness {
    #[must_use]
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    #[must_use]
    pub fn cohort_id(&self) -> &str {
        &self.cohort_id
    }

    #[must_use]
    pub const fn target_generation(&self) -> u64 {
        self.target_generation
    }

    #[must_use]
    pub fn receipt_ref(&self) -> &str {
        &self.receipt_ref
    }

    #[must_use]
    pub fn capability_ref(&self) -> &str {
        &self.capability_ref
    }

    #[must_use]
    pub const fn recorded_at_secs(&self) -> u64 {
        self.recorded_at_secs
    }

    #[must_use]
    pub fn witness_ref(&self) -> &str {
        &self.witness_ref
    }
}

/// Verifies a `2-of-4` threshold root approval claim and mints [`VerifiedThresholdQuorumWitness`].
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn admit_threshold_root_quorum_witness(
    claim: &ThresholdRootApprovalClaim,
    verifier: &dyn ThresholdApprovalVerifierPort,
    now_secs: u64,
) -> core::result::Result<VerifiedThresholdQuorumWitness, ThresholdWitnessError> {
    if !verifier.is_threshold_verifier_wired() {
        return Err(ThresholdWitnessError::UnwiredThresholdVerifier);
    }
    if !super::attestation::is_valid_cohort_ref(&claim.cohort_id) {
        return Err(ThresholdWitnessError::InvalidCohortOrNodeId);
    }
    if claim.target_generation == 0 {
        return Err(ThresholdWitnessError::InvalidGeneration);
    }
    if claim.primary_pocket_anchor != RootCustodyDomain::IphoneSecureEnclaveFaceId {
        return Err(ThresholdWitnessError::PrimaryPocketAnchorDisplaced);
    }
    if molten_preserves_core::identity::validate_ref(&claim.quorum_receipt_ref).is_err() {
        return Err(ThresholdWitnessError::InvalidContentRef("quorum_receipt_ref"));
    }
    if claim.recorded_at_secs > now_secs {
        return Err(ThresholdWitnessError::ReceiptInFutureOrExpired);
    }
    let mut seen = alloc::collections::BTreeSet::new();
    let mut primary_count = 0usize;
    for domain in &claim.participating_domains {
        if !seen.insert(*domain) {
            return Err(ThresholdWitnessError::DuplicateCustodyDomain);
        }
        if domain.is_primary_slot() {
            primary_count = primary_count.saturating_add(1);
        }
    }
    if seen.len() < 2 || primary_count == 0 {
        return Err(ThresholdWitnessError::InsufficientThresholdQuorum);
    }

    verifier.verify_threshold_quorum(claim, now_secs)?;

    let domain_vals = seen.iter().map(|d| molten_preserves_core::build::string(d.as_str())).collect();
    let witness_val = molten_preserves_core::build::record("verified-threshold-quorum-witness-v1", alloc::vec![
        molten_preserves_core::build::string(THRESHOLD_QUORUM_WITNESS_SCHEMA),
        molten_preserves_core::build::string(claim.action.as_str()),
        molten_preserves_core::build::string(&claim.cohort_id),
        molten_preserves_core::build::u64_value(claim.target_generation),
        molten_preserves_core::build::sequence(domain_vals),
        molten_preserves_core::build::string(&claim.quorum_receipt_ref),
        molten_preserves_core::build::u64_value(claim.recorded_at_secs),
    ]);
    Ok(VerifiedThresholdQuorumWitness {
        action: claim.action,
        cohort_id: claim.cohort_id.clone(),
        target_generation: claim.target_generation,
        participating_domains: seen.into_iter().collect(),
        quorum_receipt_ref: claim.quorum_receipt_ref.clone(),
        recorded_at_secs: claim.recorded_at_secs,
        witness_ref: molten_preserves_core::build::canonical_hash(&witness_val),
    })
}

/// Verifies an offline zero-network, zero-Raft Break-Glass Local Recovery drill receipt and mints
/// [`VerifiedBreakGlassDrillWitness`].
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn verify_break_glass_drill_receipt(
    claim: &BreakGlassDrillReceiptClaim,
    verifier: &dyn BreakGlassDrillVerifierPort,
    now_secs: u64,
) -> core::result::Result<VerifiedBreakGlassDrillWitness, ThresholdWitnessError> {
    if !verifier.is_break_glass_verifier_wired() {
        return Err(ThresholdWitnessError::UnwiredBreakGlassDrillVerifier);
    }
    if !super::attestation::is_valid_cohort_ref(&claim.node_id)
        || !super::attestation::is_valid_cohort_ref(&claim.cohort_id)
    {
        return Err(ThresholdWitnessError::InvalidCohortOrNodeId);
    }
    if claim.target_generation == 0 {
        return Err(ThresholdWitnessError::InvalidGeneration);
    }
    if molten_preserves_core::identity::validate_ref(&claim.receipt_ref).is_err() {
        return Err(ThresholdWitnessError::InvalidContentRef("receipt_ref"));
    }
    if molten_preserves_core::identity::validate_ref(&claim.capability_ref).is_err() {
        return Err(ThresholdWitnessError::InvalidContentRef("capability_ref"));
    }
    if claim.requires_network || claim.requires_raft_quorum {
        return Err(ThresholdWitnessError::BreakGlassViolatesOfflineInvariant);
    }
    if claim.is_delegable {
        return Err(ThresholdWitnessError::BreakGlassDelegationForbidden);
    }
    if claim.ttl_secs == 0 || claim.ttl_secs > super::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS {
        return Err(ThresholdWitnessError::BreakGlassTtlExceedsCeiling);
    }
    if !claim.mandatory_kek_rotation_required {
        return Err(ThresholdWitnessError::BreakGlassRotationRequired);
    }
    if claim.recorded_at_secs > now_secs
        || now_secs.saturating_sub(claim.recorded_at_secs) > MAX_BREAK_GLASS_DRILL_AGE_SECS
    {
        return Err(ThresholdWitnessError::ReceiptInFutureOrExpired);
    }

    verifier.verify_break_glass_drill(claim, now_secs)?;

    let witness_val = molten_preserves_core::build::record("verified-break-glass-drill-witness-v1", alloc::vec![
        molten_preserves_core::build::string(BREAK_GLASS_DRILL_WITNESS_SCHEMA),
        molten_preserves_core::build::string(&claim.node_id),
        molten_preserves_core::build::string(&claim.cohort_id),
        molten_preserves_core::build::u64_value(claim.target_generation),
        molten_preserves_core::build::string(&claim.receipt_ref),
        molten_preserves_core::build::string(&claim.capability_ref),
        molten_preserves_core::build::string(&claim.recovery_method),
        molten_preserves_core::build::u64_value(claim.recorded_at_secs),
    ]);
    Ok(VerifiedBreakGlassDrillWitness {
        node_id: claim.node_id.clone(),
        cohort_id: claim.cohort_id.clone(),
        target_generation: claim.target_generation,
        receipt_ref: claim.receipt_ref.clone(),
        capability_ref: claim.capability_ref.clone(),
        recorded_at_secs: claim.recorded_at_secs,
        witness_ref: molten_preserves_core::build::canonical_hash(&witness_val),
    })
}
