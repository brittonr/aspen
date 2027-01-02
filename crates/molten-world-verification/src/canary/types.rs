/// Exact typed fail-closed errors for shadow live-upgrade gating and rollback.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ShadowUpgradeGateError {
    UnsupportedSchema {
        schema: String,
    },
    InvalidIdentifier {
        field: &'static str,
        value: String,
    },
    InvalidDigest {
        field: &'static str,
        value: String,
    },
    MissingRollbackRecipe,
    MissingTestEvidence,
    BaseWorldGenerationMismatch {
        active_generation: u64,
        candidate_base_generation: u64,
    },
    BaseProllyRootMismatch {
        active_prolly_root: String,
        candidate_base_prolly_root: String,
    },
    ExtentAdmissionDenied {
        reason: String,
    },
    WasmPolicyDenied {
        reason: String,
    },
    ShadowRebaseFailed {
        reason: String,
    },
    WorldVerificationDenied {
        reason: String,
    },
    ReliabilitySloDenied {
        reason: String,
    },
    ReceiptLimitExceeded {
        max: usize,
    },
    CanonicalEncodingFailed {
        reason: String,
    },
    ReceiptDigestMismatch {
        expected: String,
        actual: String,
    },
    NoRollbackSnapshotAvailable,
}

impl std::fmt::Display for ShadowUpgradeGateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSchema { schema } => write!(f, "unsupported shadow upgrade gate schema '{schema}'"),
            Self::InvalidIdentifier { field, value } => write!(f, "invalid {field} '{value}'"),
            Self::InvalidDigest { field, value } => {
                write!(f, "{field} must be a 64-char lowercase hex BLAKE3 digest, got '{value}'")
            }
            Self::MissingRollbackRecipe => write!(f, "shadow upgrade requires explicit rollback_recipe_ref"),
            Self::MissingTestEvidence => write!(f, "shadow upgrade requires explicit test_evidence_ref"),
            Self::BaseWorldGenerationMismatch {
                active_generation,
                candidate_base_generation,
            } => write!(
                f,
                "candidate base generation {candidate_base_generation} does not match active world generation {active_generation}"
            ),
            Self::BaseProllyRootMismatch {
                active_prolly_root,
                candidate_base_prolly_root,
            } => write!(
                f,
                "candidate base Prolly root {candidate_base_prolly_root} does not match active {active_prolly_root}"
            ),
            Self::ExtentAdmissionDenied { reason } => write!(f, "molten-executable-extent denied staging: {reason}"),
            Self::WasmPolicyDenied { reason } => write!(f, "molten-wasm-policy-core denied candidate: {reason}"),
            Self::ShadowRebaseFailed { reason } => write!(f, "molten-spacewasm shadow rebase failed: {reason}"),
            Self::WorldVerificationDenied { reason } => write!(f, "molten-world-verification denied parity: {reason}"),
            Self::ReliabilitySloDenied { reason } => {
                write!(f, "molten-reliability-model-core SLO gate denied promotion: {reason}")
            }
            Self::ReceiptLimitExceeded { max } => write!(f, "shadow upgrade coordinator receipt bound {max} reached"),
            Self::CanonicalEncodingFailed { reason } => write!(f, "canonical Preserves encoding failed: {reason}"),
            Self::ReceiptDigestMismatch { expected, actual } => {
                write!(f, "shadow upgrade receipt_digest mismatch: expected {expected}, actual {actual}")
            }
            Self::NoRollbackSnapshotAvailable => write!(f, "no pre-upgrade snapshot available for auto-rollback"),
        }
    }
}

impl std::error::Error for ShadowUpgradeGateError {}

/// Immutable state descriptor of the live active world.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveStateSnapshot {
    pub world_id: String,
    pub generation: u64,
    pub prolly_root_digest: String,
    pub executable_extent_digest: String,
    pub spacewasm_module_digest: String,
    pub catalog_ref: String,
}

impl ActiveStateSnapshot {
    /// Validate active world snapshot fields fail-closed.
    ///
    /// # Errors
    /// Returns [`ShadowUpgradeGateError`] on invalid identifier or BLAKE3 digest.
    pub fn validate(&self) -> Result<(), ShadowUpgradeGateError> {
        super::sealing::validate_id(super::sealing::NamedField {
            field: "world_id",
            value: &self.world_id,
        })?;
        for (field, value) in [
            ("prolly_root_digest", self.prolly_root_digest.as_str()),
            ("executable_extent_digest", self.executable_extent_digest.as_str()),
            ("spacewasm_module_digest", self.spacewasm_module_digest.as_str()),
        ] {
            super::sealing::validate_hex_64(super::sealing::NamedField { field, value })?;
        }
        super::sealing::validate_id(super::sealing::NamedField {
            field: "catalog_ref",
            value: &self.catalog_ref,
        })?;
        Ok(())
    }
}

/// Candidate shadow-rebased live service upgrade specification.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowUpgradeCandidate {
    pub service_id: String,
    pub base_world_generation: u64,
    pub base_prolly_root_digest: String,
    pub candidate_extent_digest: String,
    pub candidate_wasm_module_digest: String,
    pub candidate_catalog_ref: String,
    pub migration_recipe_ref: String,
    pub rollback_recipe_ref: String,
    pub test_evidence_ref: String,
}

/// Output produced by [`super::SpaceWasmShadowPort`] after rebasing state inside a shadow world.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowRebaseOutcome {
    pub rebased_prolly_root_digest: String,
    pub shadow_receipt_digest: String,
}

/// Canonical Preserves receipt emitted upon atomic shadow-upgrade promotion or auto-rollback.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowUpgradeGateReceipt {
    pub schema: String,
    pub action: String,
    pub world_id: String,
    pub service_id: String,
    pub from_generation: u64,
    pub to_generation: u64,
    pub from_prolly_root_digest: String,
    pub to_prolly_root_digest: String,
    pub extent_receipt_digest: String,
    pub wasm_policy_receipt_digest: String,
    pub shadow_rebase_receipt_digest: String,
    pub world_verification_digest: String,
    pub reliability_slo_digest: String,
    pub receipt_digest: String,
    pub canonical_record: molten_preserves_shell::CanonicalRecord,
}
