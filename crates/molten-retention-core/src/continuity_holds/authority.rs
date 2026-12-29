//! Non-constructible typed authority witness for Continuity retention hold registration and
//! release (`#![no_std]` + `alloc`).
//!
//! Replaces raw caller-asserted booleans (`has_authority`, `has_retention_authority`) with
//! [`VerifiedRetentionAuthorityWitness`], which carries private fields, implements NO `Deserialize`
//! or `FromStr` / `TryFrom<PackedValue>`, and can ONLY be minted by [`admit_retention_authority`]
//! after validating bounds and invoking a wired [`RetentionAuthorityVerifierPort`].

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use molten_preserves_core::build;
use molten_preserves_core::identity::ContentRef;

use super::model::MAX_CONTINUITY_HOLD_TTL_TICKS;
use super::model::validate_hold_name;
use crate::vocab::MAX_REFS;

/// Schema tag bound into canonical [`VerifiedRetentionAuthorityWitness`] digests.
pub const RETENTION_AUTHORITY_WITNESS_SCHEMA: &str = "molten.retention.verified-authority-witness.v1";

/// Scoped action authorized by a [`VerifiedRetentionAuthorityWitness`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RetentionAuthorityAction {
    RegisterHold,
    ReleaseHold,
}

impl RetentionAuthorityAction {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RegisterHold => "register-hold",
            Self::ReleaseHold => "release-hold",
        }
    }
}

/// Untrusted retention-authority claim submitted for cryptographic/policy verification before
/// minting [`VerifiedRetentionAuthorityWitness`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionAuthorityClaim {
    pub action: RetentionAuthorityAction,
    pub actor_ref: ContentRef,
    pub authority_grant_ref: ContentRef,
    pub target_hold_name: String,
    pub target_hold_ref: Option<ContentRef>,
    pub policy_refs: Vec<ContentRef>,
    pub evidence_refs: Vec<ContentRef>,
    pub granted_at_tick: u64,
    pub expires_at_tick: u64,
}

/// Exact typed denial reasons emitted by [`admit_retention_authority`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetentionAuthorityError {
    UnwiredAuthorityVerifier,
    InvalidHoldName,
    MissingTargetHoldRef,
    EmptyPolicyOrEvidenceRefs,
    AuthorityRefBoundExceeded,
    AuthorityWindowInvalid,
    AuthorityExpired,
    AuthorityTtlExceedsCeiling,
    VerifierDenied(String),
}

impl core::fmt::Display for RetentionAuthorityError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnwiredAuthorityVerifier => {
                f.write_str("retention authority verifier port is not wired (fail-closed)")
            }
            Self::InvalidHoldName => f.write_str("retention authority target_hold_name is invalid"),
            Self::MissingTargetHoldRef => f.write_str("release-hold authority claim requires exact target_hold_ref"),
            Self::EmptyPolicyOrEvidenceRefs => {
                f.write_str("retention authority claim requires non-empty policy_refs and evidence_refs")
            }
            Self::AuthorityRefBoundExceeded => f.write_str("retention authority claim reference count exceeds bound"),
            Self::AuthorityWindowInvalid => {
                f.write_str("retention authority validity window is invalid or starts in the future")
            }
            Self::AuthorityExpired => f.write_str("retention authority grant has expired at current logical tick"),
            Self::AuthorityTtlExceedsCeiling => f.write_str("retention authority TTL exceeds bounded hold horizon"),
            Self::VerifierDenied(reason) => write!(f, "retention authority verifier denied claim: {reason}"),
        }
    }
}

impl core::error::Error for RetentionAuthorityError {}

/// Verification port bridging `molten-capability-authority-core` into `#![no_std]`
/// `molten-retention-core` without introducing a crate cycle.
pub trait RetentionAuthorityVerifierPort {
    /// Returns `true` ONLY when backed by real capability/authority verification.
    fn is_authority_verifier_wired(&self) -> bool;

    /// Verify `claim` at injected logical time `now_tick`.
    ///
    /// # Errors
    /// Returns [`RetentionAuthorityError::VerifierDenied`] on any authorization failure.
    fn verify_retention_authority(
        &self,
        claim: &RetentionAuthorityClaim,
        now_tick: u64,
    ) -> core::result::Result<(), RetentionAuthorityError>;
}

/// Fail-closed default [`RetentionAuthorityVerifierPort`] denying all retention mutations until
/// a capability-authority adapter is wired.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredRetentionAuthorityVerifier;

impl RetentionAuthorityVerifierPort for UnwiredRetentionAuthorityVerifier {
    fn is_authority_verifier_wired(&self) -> bool {
        false
    }

    fn verify_retention_authority(
        &self,
        _claim: &RetentionAuthorityClaim,
        _now_tick: u64,
    ) -> core::result::Result<(), RetentionAuthorityError> {
        Err(RetentionAuthorityError::UnwiredAuthorityVerifier)
    }
}

/// Non-constructible, non-deserializable proof witness authorizing a single Continuity retention
/// hold registration or release.
///
/// Private fields guarantee no external caller can forge a witness via struct literals,
/// deserialization, or raw booleans.
///
/// ```compile_fail
/// use molten_retention_core::continuity_holds::VerifiedRetentionAuthorityWitness;
///
/// fn try_parse<T: core::str::FromStr>(raw: &str) -> Result<T, T::Err> {
///     raw.parse()
/// }
/// let _ = try_parse::<VerifiedRetentionAuthorityWitness>("forged");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRetentionAuthorityWitness {
    action: RetentionAuthorityAction,
    actor_ref: ContentRef,
    authority_grant_ref: ContentRef,
    target_hold_name: String,
    target_hold_ref: Option<ContentRef>,
    evidence_refs: Vec<ContentRef>,
    granted_at_tick: u64,
    expires_at_tick: u64,
    witness_digest_ref: ContentRef,
}

impl VerifiedRetentionAuthorityWitness {
    #[must_use]
    pub const fn action(&self) -> RetentionAuthorityAction {
        self.action
    }

    #[must_use]
    pub fn actor_ref(&self) -> &ContentRef {
        &self.actor_ref
    }

    #[must_use]
    pub fn authority_grant_ref(&self) -> &ContentRef {
        &self.authority_grant_ref
    }

    #[must_use]
    pub fn target_hold_name(&self) -> &str {
        &self.target_hold_name
    }

    #[must_use]
    pub fn target_hold_ref(&self) -> Option<&ContentRef> {
        self.target_hold_ref.as_ref()
    }

    #[must_use]
    pub fn evidence_refs(&self) -> &[ContentRef] {
        &self.evidence_refs
    }

    #[must_use]
    pub const fn granted_at_tick(&self) -> u64 {
        self.granted_at_tick
    }

    #[must_use]
    pub const fn expires_at_tick(&self) -> u64 {
        self.expires_at_tick
    }

    #[must_use]
    pub fn witness_digest_ref(&self) -> &ContentRef {
        &self.witness_digest_ref
    }

    #[must_use]
    pub const fn is_valid_at(&self, now_tick: u64) -> bool {
        now_tick >= self.granted_at_tick && now_tick < self.expires_at_tick
    }
}

/// Validates a [`RetentionAuthorityClaim`] through `verifier` at injected logical time `now_tick`
/// and mints a non-constructible [`VerifiedRetentionAuthorityWitness`].
///
/// # Errors
/// Returns an exact [`RetentionAuthorityError`] variant on unwired verifier, malformed claim,
/// expired/out-of-bounds window, or verifier denial.
// r[impl molten.world_commit.continuity_snapshot_retention]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]
pub fn admit_retention_authority(
    claim: &RetentionAuthorityClaim,
    verifier: &dyn RetentionAuthorityVerifierPort,
    now_tick: u64,
) -> core::result::Result<VerifiedRetentionAuthorityWitness, RetentionAuthorityError> {
    if !verifier.is_authority_verifier_wired() {
        return Err(RetentionAuthorityError::UnwiredAuthorityVerifier);
    }
    if validate_hold_name(&claim.target_hold_name).is_err() {
        return Err(RetentionAuthorityError::InvalidHoldName);
    }
    if claim.action == RetentionAuthorityAction::ReleaseHold && claim.target_hold_ref.is_none() {
        return Err(RetentionAuthorityError::MissingTargetHoldRef);
    }
    if claim.policy_refs.is_empty() || claim.evidence_refs.is_empty() {
        return Err(RetentionAuthorityError::EmptyPolicyOrEvidenceRefs);
    }
    let total_refs = (claim.policy_refs.len() as u64).saturating_add(claim.evidence_refs.len() as u64);
    if total_refs > MAX_REFS {
        return Err(RetentionAuthorityError::AuthorityRefBoundExceeded);
    }
    if claim.expires_at_tick <= claim.granted_at_tick || now_tick < claim.granted_at_tick {
        return Err(RetentionAuthorityError::AuthorityWindowInvalid);
    }
    if now_tick >= claim.expires_at_tick {
        return Err(RetentionAuthorityError::AuthorityExpired);
    }
    let ttl = claim.expires_at_tick.saturating_sub(claim.granted_at_tick);
    if ttl > MAX_CONTINUITY_HOLD_TTL_TICKS {
        return Err(RetentionAuthorityError::AuthorityTtlExceedsCeiling);
    }

    verifier.verify_retention_authority(claim, now_tick)?;

    let mut evidence_refs = claim.evidence_refs.clone();
    evidence_refs.sort();
    evidence_refs.dedup();

    let target_ref_value = match &claim.target_hold_ref {
        Some(r) => build::record("some", vec![build::string(r.as_str())]),
        None => build::record("none", Vec::new()),
    };
    let ev_seq = evidence_refs.iter().map(|r| build::string(r.as_str())).collect();
    let witness_value = build::record("verified-retention-authority-witness-v1", vec![
        build::string(RETENTION_AUTHORITY_WITNESS_SCHEMA),
        build::string(claim.action.as_str()),
        build::string(claim.actor_ref.as_str()),
        build::string(claim.authority_grant_ref.as_str()),
        build::string(&claim.target_hold_name),
        target_ref_value,
        build::sequence(ev_seq),
        build::u64_value(claim.granted_at_tick),
        build::u64_value(claim.expires_at_tick),
    ]);

    Ok(VerifiedRetentionAuthorityWitness {
        action: claim.action,
        actor_ref: claim.actor_ref.clone(),
        authority_grant_ref: claim.authority_grant_ref.clone(),
        target_hold_name: claim.target_hold_name.clone(),
        target_hold_ref: claim.target_hold_ref.clone(),
        evidence_refs,
        granted_at_tick: claim.granted_at_tick,
        expires_at_tick: claim.expires_at_tick,
        witness_digest_ref: ContentRef::of_value(&witness_value),
    })
}
