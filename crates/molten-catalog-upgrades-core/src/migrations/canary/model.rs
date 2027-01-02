//! Types, error variants, and gate port definitions for shadow-rebased catalog live upgrades.

use alloc::string::ToString;

/// Canonical schema identifier for shadow-rebased catalog upgrade receipts.
pub const SHADOW_REBASE_UPGRADE_SCHEMA_V1: &str = "aspen.shadow-rebase-upgrade.v1";

/// Maximum audit receipts retained inside one [`ShadowUpgradeState`].
pub const MAX_SHADOW_UPGRADE_AUDIT_ENTRIES: usize = 256;

const MAX_ID_BYTES: usize = 128;
const BLAKE3_HEX_LEN: usize = 64;

/// Exact typed fail-closed errors for shadow-rebased live upgrades.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ShadowUpgradeError {
    InvalidIdentifier {
        field: &'static str,
        value: alloc::string::String,
    },
    InvalidDigest {
        field: &'static str,
        value: alloc::string::String,
    },
    MissingRollbackRecipe,
    MissingTestEvidence,
    BaseWorldGenerationMismatch {
        active_generation: u64,
        proposed_base_generation: u64,
    },
    BaseProllyRootMismatch {
        active_prolly_root: alloc::string::String,
        proposed_base_prolly_root: alloc::string::String,
    },
    PolicyDenied,
    VerificationDenied,
    ReliabilitySloRegressed,
    RollbackUnverified,
    AuditTrailFull {
        max: usize,
    },
    NoPriorWorldForRollback,
}

impl core::fmt::Display for ShadowUpgradeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidIdentifier { field, value } => write!(f, "invalid {field} '{value}'"),
            Self::InvalidDigest { field, value } => {
                write!(f, "{field} must be a 64-char lowercase hex BLAKE3 digest, got '{value}'")
            }
            Self::MissingRollbackRecipe => {
                write!(f, "shadow upgrade proposal requires an explicit rollback recipe ref")
            }
            Self::MissingTestEvidence => write!(f, "shadow upgrade proposal requires an explicit test-evidence ref"),
            Self::BaseWorldGenerationMismatch {
                active_generation,
                proposed_base_generation,
            } => write!(
                f,
                "shadow rebase base generation {proposed_base_generation} does not match active generation {active_generation}"
            ),
            Self::BaseProllyRootMismatch {
                active_prolly_root,
                proposed_base_prolly_root,
            } => write!(
                f,
                "shadow rebase base Prolly root {proposed_base_prolly_root} does not match active {active_prolly_root}"
            ),
            Self::PolicyDenied => write!(f, "molten-wasm-policy-core denied shadow upgrade promotion"),
            Self::VerificationDenied => write!(f, "molten-world-verification denied shadow upgrade promotion"),
            Self::ReliabilitySloRegressed => write!(f, "molten-reliability-model-core SLO gate denied promotion"),
            Self::RollbackUnverified => write!(f, "shadow rollback drill was not verified before promotion"),
            Self::AuditTrailFull { max } => write!(f, "shadow upgrade audit trail reached bound {max}"),
            Self::NoPriorWorldForRollback => write!(f, "no prior world head is retained for automatic rollback"),
        }
    }
}

impl core::error::Error for ShadowUpgradeError {}

/// Immutable snapshot of the active running world head.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveWorldHead {
    pub world_id: alloc::string::String,
    pub generation: u64,
    pub active_prolly_root_digest: alloc::string::String,
    pub active_extent_digest: alloc::string::String,
    pub active_wasm_module_digest: alloc::string::String,
    pub active_catalog_ref: alloc::string::String,
}

impl ActiveWorldHead {
    /// Validate active world head fields fail-closed.
    ///
    /// # Errors
    /// Returns [`ShadowUpgradeError`] on invalid identifier or BLAKE3 digest.
    pub fn validate(&self) -> Result<(), ShadowUpgradeError> {
        validate_id(molten_preserves_core::view::FieldLabel("world_id"), &self.world_id)?;
        validate_hex_64(
            molten_preserves_core::view::FieldLabel("active_prolly_root_digest"),
            &self.active_prolly_root_digest,
        )?;
        validate_hex_64(molten_preserves_core::view::FieldLabel("active_extent_digest"), &self.active_extent_digest)?;
        validate_hex_64(
            molten_preserves_core::view::FieldLabel("active_wasm_module_digest"),
            &self.active_wasm_module_digest,
        )?;
        validate_id(molten_preserves_core::view::FieldLabel("active_catalog_ref"), &self.active_catalog_ref)?;
        Ok(())
    }
}

/// Shadow-rebased live upgrade proposal submitted to independent policy, verification, and SLO
/// gates via [`ShadowUpgradeGatesPort`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowRebaseProposal {
    pub service_id: alloc::string::String,
    pub base_world_generation: u64,
    pub base_prolly_root_digest: alloc::string::String,
    pub rebased_prolly_root_digest: alloc::string::String,
    pub candidate_extent_digest: alloc::string::String,
    pub candidate_wasm_module_digest: alloc::string::String,
    pub candidate_catalog_ref: alloc::string::String,
    pub migration_recipe_ref: alloc::string::String,
    pub rollback_recipe_ref: alloc::string::String,
    pub test_evidence_ref: alloc::string::String,
}

/// Verified gate digests returned by [`ShadowUpgradeGatesPort`] after independent checks pass.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedShadowGateDigests {
    pub policy_admission_digest: alloc::string::String,
    pub world_verification_digest: alloc::string::String,
    pub reliability_slo_digest: alloc::string::String,
}

/// Explicit independent verification port for shadow live-upgrade promotion gates.
///
/// Prevents callers from self-asserting boolean admission flags: every promotion must independently
/// pass Wasm policy admission, shadow-world verification, reliability SLO evaluation, and rollback
/// drill verification before `ShadowUpgradeState` may advance.
pub trait ShadowUpgradeGatesPort {
    /// Verify `molten-wasm-policy-core` admission for `proposal` and return its BLAKE3 receipt
    /// digest.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeError::PolicyDenied`].
    fn verify_wasm_policy(
        &mut self,
        proposal: &ShadowRebaseProposal,
    ) -> Result<alloc::string::String, ShadowUpgradeError>;

    /// Verify `molten-world-verification` parity for `proposal` and return its BLAKE3 receipt
    /// digest.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeError::VerificationDenied`].
    fn verify_world_parity(
        &mut self,
        active: &ActiveWorldHead,
        proposal: &ShadowRebaseProposal,
    ) -> Result<alloc::string::String, ShadowUpgradeError>;

    /// Verify `molten-reliability-model-core` SLO + rollback drill and return its BLAKE3 receipt
    /// digest.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeError::ReliabilitySloRegressed`] or
    /// [`ShadowUpgradeError::RollbackUnverified`].
    fn verify_reliability_and_rollback(
        &mut self,
        proposal: &ShadowRebaseProposal,
    ) -> Result<alloc::string::String, ShadowUpgradeError>;
}

/// Canonical receipt recording either an atomic promotion or an automatic SLO rollback.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowUpgradeReceipt {
    pub schema: alloc::string::String,
    pub action: alloc::string::String,
    pub world_id: alloc::string::String,
    pub service_id: alloc::string::String,
    pub from_generation: u64,
    pub to_generation: u64,
    pub from_prolly_root_digest: alloc::string::String,
    pub to_prolly_root_digest: alloc::string::String,
    pub receipt_ref: alloc::string::String,
}

/// Bounded state machine holding the active running world head and rollback snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowUpgradeState {
    pub active_world: ActiveWorldHead,
    pub rollback_target: Option<ActiveWorldHead>,
    pub audit_trail: alloc::vec::Vec<ShadowUpgradeReceipt>,
}

impl ShadowUpgradeState {
    /// Initialize a shadow-upgrade coordinator state from a validated active world head.
    ///
    /// # Errors
    /// Fails closed if `active_world` has invalid fields.
    pub fn new(active_world: ActiveWorldHead) -> Result<Self, ShadowUpgradeError> {
        active_world.validate()?;
        Ok(Self {
            active_world,
            rollback_target: None,
            audit_trail: alloc::vec::Vec::new(),
        })
    }
}

pub(super) fn validate_hex_64(
    field: molten_preserves_core::view::FieldLabel<'static>,
    value: &str,
) -> Result<(), ShadowUpgradeError> {
    let is_valid =
        value.len() == BLAKE3_HEX_LEN && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_valid {
        return Err(ShadowUpgradeError::InvalidDigest {
            field: field.as_str(),
            value: value.to_string(),
        });
    }
    Ok(())
}

pub(super) fn validate_id(
    field: molten_preserves_core::view::FieldLabel<'static>,
    value: &str,
) -> Result<(), ShadowUpgradeError> {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(ShadowUpgradeError::InvalidIdentifier {
            field: field.as_str(),
            value: value.to_string(),
        });
    }
    Ok(())
}
