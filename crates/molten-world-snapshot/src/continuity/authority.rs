//! Non-constructible typed authority and schema admission witnesses for pure Continuity
//! `WorldCommit` restore planning.
//!
//! Replaces raw caller-asserted booleans (`is_current_authority_admitted`,
//! `is_current_schema_admitted`) with [`VerifiedRestoreAuthorityWitness`] and
//! [`VerifiedRestoreSchemaWitness`], which carry private fields, NEVER derive `serde::Deserialize`,
//! and can ONLY be minted through [`admit_continuity_restore_authority`] and
//! [`admit_continuity_restore_schema`] backed by wired verifier ports.

use molten_preserves_core::identity::ContentRef;
use molten_preserves_core::identity::domain_ref;

/// Maximum bounded validity window (in logical ticks) for a restore authority witness.
pub const MAX_RESTORE_AUTHORITY_WINDOW_TICKS: u64 = 900;

/// Untrusted restore-authority claim submitted before minting [`VerifiedRestoreAuthorityWitness`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityRestoreAuthorityClaim {
    pub commit_ref: String,
    pub namespace_id: String,
    pub requester_ref: String,
    pub authority_grant_ref: String,
    pub granted_at_tick: u64,
    pub expires_at_tick: u64,
}

/// Untrusted restore-schema admission claim submitted before minting
/// [`VerifiedRestoreSchemaWitness`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityRestoreSchemaClaim {
    pub commit_ref: String,
    pub profile_ref: String,
    pub schema_id: String,
    pub schema_digest_ref: String,
}

/// Exact typed denial reasons for Continuity restore authority and schema witness admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreAdmissionError {
    UnwiredAuthorityVerifier,
    UnwiredSchemaVerifier,
    InvalidContentRef(&'static str),
    EmptyField(&'static str),
    InvalidAuthorityWindow,
    AuthorityWitnessExpired,
    AuthorityWindowExceedsCeiling,
    AuthorityVerifierDenied(String),
    SchemaVerifierDenied(String),
}

impl core::fmt::Display for RestoreAdmissionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnwiredAuthorityVerifier => f.write_str("restore authority verifier port is not wired (fail-closed)"),
            Self::UnwiredSchemaVerifier => f.write_str("restore schema verifier port is not wired (fail-closed)"),
            Self::InvalidContentRef(field) => write!(f, "invalid canonical blake3 ref for {field}"),
            Self::EmptyField(field) => write!(f, "restore admission field `{field}` must not be empty"),
            Self::InvalidAuthorityWindow => f.write_str("restore authority validity window is invalid"),
            Self::AuthorityWitnessExpired => f.write_str("restore authority witness has expired"),
            Self::AuthorityWindowExceedsCeiling => {
                f.write_str("restore authority validity window exceeds <= 900 tick ceiling")
            }
            Self::AuthorityVerifierDenied(msg) => write!(f, "restore authority verifier denied claim: {msg}"),
            Self::SchemaVerifierDenied(msg) => write!(f, "restore schema verifier denied claim: {msg}"),
        }
    }
}

impl core::error::Error for RestoreAdmissionError {}

/// Verification port bridging `molten-capability-authority-core` authority checks into
/// `molten-world-snapshot`.
pub trait RestoreAuthorityVerifierPort {
    /// Returns `true` ONLY when backed by real current-authority verification.
    fn is_authority_verifier_wired(&self) -> bool;

    /// Verify that `claim` holds current, unrevoked restore authority at `now_tick`.
    fn verify_restore_authority(
        &self,
        claim: &ContinuityRestoreAuthorityClaim,
        now_tick: u64,
    ) -> Result<(), RestoreAdmissionError>;
}

/// Fail-closed default [`RestoreAuthorityVerifierPort`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredRestoreAuthorityVerifier;

impl RestoreAuthorityVerifierPort for UnwiredRestoreAuthorityVerifier {
    fn is_authority_verifier_wired(&self) -> bool {
        false
    }

    fn verify_restore_authority(
        &self,
        _claim: &ContinuityRestoreAuthorityClaim,
        _now_tick: u64,
    ) -> Result<(), RestoreAdmissionError> {
        Err(RestoreAdmissionError::UnwiredAuthorityVerifier)
    }
}

/// Verification port bridging current schema admission into `molten-world-snapshot`.
pub trait RestoreSchemaVerifierPort {
    /// Returns `true` ONLY when backed by real schema admission verification.
    fn is_schema_verifier_wired(&self) -> bool;

    /// Verify that `claim` satisfies current restore schema admission.
    fn verify_restore_schema(&self, claim: &ContinuityRestoreSchemaClaim) -> Result<(), RestoreAdmissionError>;
}

/// Fail-closed default [`RestoreSchemaVerifierPort`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredRestoreSchemaVerifier;

impl RestoreSchemaVerifierPort for UnwiredRestoreSchemaVerifier {
    fn is_schema_verifier_wired(&self) -> bool {
        false
    }

    fn verify_restore_schema(&self, _claim: &ContinuityRestoreSchemaClaim) -> Result<(), RestoreAdmissionError> {
        Err(RestoreAdmissionError::UnwiredSchemaVerifier)
    }
}

/// Non-constructible, non-deserializable proof witness proving current restore authority
/// admission for a specific `WorldCommit` and bounded logical-time window.
///
/// ```compile_fail
/// use molten_world_snapshot::continuity::VerifiedRestoreAuthorityWitness;
///
/// fn try_de<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, serde_json::Error> {
///     serde_json::from_str(raw)
/// }
/// let _ = try_de::<VerifiedRestoreAuthorityWitness>("{}");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRestoreAuthorityWitness {
    commit_ref: String,
    namespace_id: String,
    requester_ref: String,
    authority_grant_ref: String,
    granted_at_tick: u64,
    expires_at_tick: u64,
    witness_ref: String,
}

impl VerifiedRestoreAuthorityWitness {
    #[must_use]
    pub fn commit_ref(&self) -> &str {
        &self.commit_ref
    }

    #[must_use]
    pub fn namespace_id(&self) -> &str {
        &self.namespace_id
    }

    #[must_use]
    pub fn requester_ref(&self) -> &str {
        &self.requester_ref
    }

    #[must_use]
    pub fn authority_grant_ref(&self) -> &str {
        &self.authority_grant_ref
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
    pub fn witness_ref(&self) -> &str {
        &self.witness_ref
    }

    #[must_use]
    pub const fn is_valid_at(&self, now_tick: u64) -> bool {
        now_tick >= self.granted_at_tick && now_tick < self.expires_at_tick
    }
}

/// Non-constructible, non-deserializable proof witness proving current schema admission for a
/// specific `WorldCommit` and `SnapshotProfileRef`.
///
/// ```compile_fail
/// use molten_world_snapshot::continuity::VerifiedRestoreSchemaWitness;
///
/// fn try_de<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T, serde_json::Error> {
///     serde_json::from_str(raw)
/// }
/// let _ = try_de::<VerifiedRestoreSchemaWitness>("{}");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRestoreSchemaWitness {
    commit_ref: String,
    profile_ref: String,
    schema_id: String,
    schema_digest_ref: String,
    witness_ref: String,
}

impl VerifiedRestoreSchemaWitness {
    #[must_use]
    pub fn commit_ref(&self) -> &str {
        &self.commit_ref
    }

    #[must_use]
    pub fn profile_ref(&self) -> &str {
        &self.profile_ref
    }

    #[must_use]
    pub fn schema_id(&self) -> &str {
        &self.schema_id
    }

    #[must_use]
    pub fn schema_digest_ref(&self) -> &str {
        &self.schema_digest_ref
    }

    #[must_use]
    pub fn witness_ref(&self) -> &str {
        &self.witness_ref
    }
}

/// Validates a [`ContinuityRestoreAuthorityClaim`] through `verifier` at injected `now_tick` and
/// mints a non-constructible [`VerifiedRestoreAuthorityWitness`].
// r[impl molten.world_commit.continuity_snapshot_retention]
pub fn admit_continuity_restore_authority(
    claim: &ContinuityRestoreAuthorityClaim,
    verifier: &dyn RestoreAuthorityVerifierPort,
    now_tick: u64,
) -> Result<VerifiedRestoreAuthorityWitness, RestoreAdmissionError> {
    if !verifier.is_authority_verifier_wired() {
        return Err(RestoreAdmissionError::UnwiredAuthorityVerifier);
    }
    require_blake3_ref(&claim.commit_ref, "commit_ref")?;
    require_blake3_ref(&claim.requester_ref, "requester_ref")?;
    require_blake3_ref(&claim.authority_grant_ref, "authority_grant_ref")?;
    if claim.namespace_id.trim().is_empty() {
        return Err(RestoreAdmissionError::EmptyField("namespace_id"));
    }
    if claim.expires_at_tick <= claim.granted_at_tick || now_tick < claim.granted_at_tick {
        return Err(RestoreAdmissionError::InvalidAuthorityWindow);
    }
    if now_tick >= claim.expires_at_tick {
        return Err(RestoreAdmissionError::AuthorityWitnessExpired);
    }
    if claim.expires_at_tick.saturating_sub(claim.granted_at_tick) > MAX_RESTORE_AUTHORITY_WINDOW_TICKS {
        return Err(RestoreAdmissionError::AuthorityWindowExceedsCeiling);
    }

    verifier.verify_restore_authority(claim, now_tick)?;

    let preimage = format!(
        "{}\0{}\0{}\0{}\0{}\0{}",
        claim.commit_ref,
        claim.namespace_id,
        claim.requester_ref,
        claim.authority_grant_ref,
        claim.granted_at_tick,
        claim.expires_at_tick
    );
    let witness_ref = domain_ref("molten.world-commit.restore-authority-witness.v1", preimage.as_bytes()).into_string();

    Ok(VerifiedRestoreAuthorityWitness {
        commit_ref: claim.commit_ref.clone(),
        namespace_id: claim.namespace_id.clone(),
        requester_ref: claim.requester_ref.clone(),
        authority_grant_ref: claim.authority_grant_ref.clone(),
        granted_at_tick: claim.granted_at_tick,
        expires_at_tick: claim.expires_at_tick,
        witness_ref,
    })
}

/// Validates a [`ContinuityRestoreSchemaClaim`] through `verifier` and mints a non-constructible
/// [`VerifiedRestoreSchemaWitness`].
// r[impl molten.world_commit.continuity_snapshot_retention]
pub fn admit_continuity_restore_schema(
    claim: &ContinuityRestoreSchemaClaim,
    verifier: &dyn RestoreSchemaVerifierPort,
) -> Result<VerifiedRestoreSchemaWitness, RestoreAdmissionError> {
    if !verifier.is_schema_verifier_wired() {
        return Err(RestoreAdmissionError::UnwiredSchemaVerifier);
    }
    require_blake3_ref(&claim.commit_ref, "commit_ref")?;
    require_blake3_ref(&claim.profile_ref, "profile_ref")?;
    require_blake3_ref(&claim.schema_digest_ref, "schema_digest_ref")?;
    if claim.schema_id.trim().is_empty() {
        return Err(RestoreAdmissionError::EmptyField("schema_id"));
    }

    verifier.verify_restore_schema(claim)?;

    let preimage =
        format!("{}\0{}\0{}\0{}", claim.commit_ref, claim.profile_ref, claim.schema_id, claim.schema_digest_ref);
    let witness_ref = domain_ref("molten.world-commit.restore-schema-witness.v1", preimage.as_bytes()).into_string();

    Ok(VerifiedRestoreSchemaWitness {
        commit_ref: claim.commit_ref.clone(),
        profile_ref: claim.profile_ref.clone(),
        schema_id: claim.schema_id.clone(),
        schema_digest_ref: claim.schema_digest_ref.clone(),
        witness_ref,
    })
}

fn require_blake3_ref(raw: &str, field: &'static str) -> Result<(), RestoreAdmissionError> {
    ContentRef::parse(raw).map(|_| ()).map_err(|_| RestoreAdmissionError::InvalidContentRef(field))
}
