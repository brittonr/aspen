//! Non-constructible typed authority and schema admission witnesses for pure Continuity
//! `WorldCommit` restore planning.
//!
//! Replaces raw caller-asserted booleans (`is_current_authority_admitted`,
//! `is_current_schema_admitted`) with [`VerifiedRestoreAuthorityWitness`] and
//! [`VerifiedRestoreSchemaWitness`], which carry private fields, NEVER derive `serde::Deserialize`,
//! and can ONLY be minted through [`admit_continuity_restore_authority`] and
//! [`admit_continuity_restore_schema`] backed by wired verifier ports.

mod witness;

pub use witness::VerifiedRestoreAuthorityWitness;
pub use witness::VerifiedRestoreSchemaWitness;
pub use witness::admit_continuity_restore_authority;
pub use witness::admit_continuity_restore_schema;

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
#[octet::sealed_enum]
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
