//! End-to-end shadow live-upgrade verification, atomic promotion, and reliability auto-rollback
//! coordinator (`r[aspen.w9.shadow_live_upgrade]`).
//!
//! Coordinates explicit typed ports across:
//! 1. `molten-executable-extent` (`ExtentAdmissionPort`)
//! 2. `molten-wasm-policy-core` (`WasmPolicyPort`)
//! 3. `molten-spacewasm` (`SpaceWasmShadowPort`)
//! 4. `molten-world-verification` (`WorldParityVerificationPort`)
//! 5. `molten-reliability-model-core` (`ReliabilitySloPort`)
//!
//! **Fail-closed no-mutation law**: Any denial from ANY port aborts promotion with the exact typed
//! [`ShadowUpgradeGateError`] and ZERO mutation to [`ActiveWorldSnapshot`]. Post-promotion SLO
//! regression triggers deterministic atomic rollback to the retained pre-upgrade snapshot.

/// Canonical schema identifier for Wave 9 shadow live-upgrade verification receipts.
pub const SHADOW_UPGRADE_GATE_SCHEMA_V1: &str = "aspen.shadow-live-upgrade-gate.v1";

/// Canonical Preserves record label for shadow live-upgrade gate receipts.
pub const SHADOW_UPGRADE_GATE_RECORD: &str = "aspen-shadow-live-upgrade-receipt-v1";

/// Domain-separation context for canonical shadow live-upgrade receipt digests.
pub const SHADOW_UPGRADE_GATE_DOMAIN_V1: &str = "aspen.shadow-live-upgrade-gate.v1";

/// Maximum receipts retained inside one [`ShadowUpgradeCoordinator`].
pub const MAX_SHADOW_UPGRADE_RECEIPTS: usize = 256;

const SHADOW_UPGRADE_PRESERVES_CONTEXT: &str = "onixresearch.molten.world-verification.shadow-upgrade.v1";
const MAX_SHADOW_UPGRADE_RECEIPT_BYTES: usize = 524_288;
const MAX_ID_BYTES: usize = 128;
const BLAKE3_HEX_LEN: usize = 64;

/// Exact typed fail-closed errors for shadow live-upgrade gating and rollback.
#[derive(Clone, Debug, Eq, PartialEq)]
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
pub struct ActiveWorldSnapshot {
    pub world_id: String,
    pub generation: u64,
    pub prolly_root_digest: String,
    pub executable_extent_digest: String,
    pub spacewasm_module_digest: String,
    pub catalog_ref: String,
}

impl ActiveWorldSnapshot {
    /// Validate active world snapshot fields fail-closed.
    ///
    /// # Errors
    /// Returns [`ShadowUpgradeGateError`] on invalid identifier or BLAKE3 digest.
    pub fn validate(&self) -> Result<(), ShadowUpgradeGateError> {
        validate_id("world_id", &self.world_id)?;
        validate_hex_64("prolly_root_digest", &self.prolly_root_digest)?;
        validate_hex_64("executable_extent_digest", &self.executable_extent_digest)?;
        validate_hex_64("spacewasm_module_digest", &self.spacewasm_module_digest)?;
        validate_id("catalog_ref", &self.catalog_ref)?;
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

/// Output produced by [`SpaceWasmShadowPort`] after rebasing state inside a shadow world.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowRebaseOutcome {
    pub rebased_prolly_root_digest: String,
    pub shadow_receipt_digest: String,
}

/// Explicit port for `molten-executable-extent` shadow staging & W^X admission.
pub trait ExtentAdmissionPort {
    /// Admit and remeasure the candidate executable extent for shadow staging.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeGateError::ExtentAdmissionDenied`].
    fn admit_extent(&mut self, candidate: &ShadowUpgradeCandidate) -> Result<String, ShadowUpgradeGateError>;
}

/// Explicit port for `molten-wasm-policy-core` component & capability admission.
pub trait WasmPolicyPort {
    /// Admit the candidate Wasm module against the active policy profile.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeGateError::WasmPolicyDenied`].
    fn admit_wasm_policy(&mut self, candidate: &ShadowUpgradeCandidate) -> Result<String, ShadowUpgradeGateError>;
}

/// Explicit port for `molten-spacewasm` isolated shadow-world state rebasing.
pub trait SpaceWasmShadowPort {
    /// Rebase live state onto the candidate Wasm module inside a shadow world.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeGateError::ShadowRebaseFailed`].
    fn rebase_in_shadow(
        &mut self,
        active: &ActiveWorldSnapshot,
        candidate: &ShadowUpgradeCandidate,
    ) -> Result<ShadowRebaseOutcome, ShadowUpgradeGateError>;
}

/// Explicit port for `molten-world-verification` shadow parity & fault-conformance checking.
pub trait WorldParityVerificationPort {
    /// Verify shadow-world state parity and crash-restart conformance before promotion.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeGateError::WorldVerificationDenied`].
    fn verify_shadow_world(
        &mut self,
        active: &ActiveWorldSnapshot,
        candidate: &ShadowUpgradeCandidate,
        rebased: &ShadowRebaseOutcome,
    ) -> Result<String, ShadowUpgradeGateError>;
}

/// Explicit port for `molten-reliability-model-core` SLO and rollback-drill evaluation.
pub trait ReliabilitySloPort {
    /// Evaluate shadow or post-promotion SLO metrics against reliability bounds.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeGateError::ReliabilitySloDenied`].
    fn evaluate_slo(
        &mut self,
        candidate: &ShadowUpgradeCandidate,
        rebased: &ShadowRebaseOutcome,
    ) -> Result<String, ShadowUpgradeGateError>;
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
    pub canonical_record: molten_preserves_shell::CanonicalPreservesRecord,
}

/// Coordinator owning the active world head, rollback snapshot, and bounded canonical receipt log.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowUpgradeCoordinator {
    active_world: ActiveWorldSnapshot,
    rollback_snapshot: Option<ActiveWorldSnapshot>,
    receipts: Vec<ShadowUpgradeGateReceipt>,
}

impl ShadowUpgradeCoordinator {
    /// Create a coordinator anchored at a validated live [`ActiveWorldSnapshot`].
    ///
    /// # Errors
    /// Fails closed if `active_world` contains invalid identifiers or BLAKE3 digests.
    pub fn new(active_world: ActiveWorldSnapshot) -> Result<Self, ShadowUpgradeGateError> {
        active_world.validate()?;
        Ok(Self {
            active_world,
            rollback_snapshot: None,
            receipts: Vec::new(),
        })
    }

    #[must_use]
    pub const fn active_world(&self) -> &ActiveWorldSnapshot {
        &self.active_world
    }

    #[must_use]
    pub const fn rollback_snapshot(&self) -> Option<&ActiveWorldSnapshot> {
        self.rollback_snapshot.as_ref()
    }

    #[must_use]
    pub fn receipts(&self) -> &[ShadowUpgradeGateReceipt] {
        &self.receipts
    }

    /// Execute the full 5-gate shadow-rebased live upgrade pipeline and atomically promote on
    /// unanimous admission.
    ///
    /// If ANY validation check or port denies, returns the exact [`ShadowUpgradeGateError`] and
    /// guarantees `self.active_world` and `self.receipts` remain bit-for-bit unchanged.
    ///
    /// # Errors
    /// Returns [`ShadowUpgradeGateError`] on any validation, extent, Wasm policy, shadow rebase,
    /// world verification, reliability SLO, or bound failure.
    // r[impl aspen.w9.shadow_live_upgrade]
    pub fn execute_shadow_upgrade<EX, WP, SW, WV, RS>(
        &mut self,
        candidate: &ShadowUpgradeCandidate,
        extent_port: &mut EX,
        wasm_policy_port: &mut WP,
        spacewasm_port: &mut SW,
        verification_port: &mut WV,
        reliability_port: &mut RS,
    ) -> Result<ShadowUpgradeGateReceipt, ShadowUpgradeGateError>
    where
        EX: ExtentAdmissionPort,
        WP: WasmPolicyPort,
        SW: SpaceWasmShadowPort,
        WV: WorldParityVerificationPort,
        RS: ReliabilitySloPort,
    {
        self.active_world.validate()?;
        validate_candidate(candidate)?;

        if candidate.base_world_generation != self.active_world.generation {
            return Err(ShadowUpgradeGateError::BaseWorldGenerationMismatch {
                active_generation: self.active_world.generation,
                candidate_base_generation: candidate.base_world_generation,
            });
        }
        if candidate.base_prolly_root_digest != self.active_world.prolly_root_digest {
            return Err(ShadowUpgradeGateError::BaseProllyRootMismatch {
                active_prolly_root: self.active_world.prolly_root_digest.clone(),
                candidate_base_prolly_root: candidate.base_prolly_root_digest.clone(),
            });
        }
        if self.receipts.len() >= MAX_SHADOW_UPGRADE_RECEIPTS {
            return Err(ShadowUpgradeGateError::ReceiptLimitExceeded {
                max: MAX_SHADOW_UPGRADE_RECEIPTS,
            });
        }

        // Gate 1: molten-executable-extent admission & W^X remeasurement.
        let extent_receipt_digest = extent_port.admit_extent(candidate)?;
        validate_hex_64("extent_receipt_digest", &extent_receipt_digest)?;

        // Gate 2: molten-wasm-policy-core capability & resource policy admission.
        let wasm_policy_receipt_digest = wasm_policy_port.admit_wasm_policy(candidate)?;
        validate_hex_64("wasm_policy_receipt_digest", &wasm_policy_receipt_digest)?;

        // Gate 3: molten-spacewasm isolated shadow-world Prolly rebase & probe.
        let rebased = spacewasm_port.rebase_in_shadow(&self.active_world, candidate)?;
        validate_hex_64("rebased_prolly_root_digest", &rebased.rebased_prolly_root_digest)?;
        validate_hex_64("shadow_receipt_digest", &rebased.shadow_receipt_digest)?;

        // Gate 4: molten-world-verification parity & fault-conformance verification.
        let world_verification_digest =
            verification_port.verify_shadow_world(&self.active_world, candidate, &rebased)?;
        validate_hex_64("world_verification_digest", &world_verification_digest)?;

        // Gate 5: molten-reliability-model-core SLO & rollback-drill admission.
        let reliability_slo_digest = reliability_port.evaluate_slo(candidate, &rebased)?;
        validate_hex_64("reliability_slo_digest", &reliability_slo_digest)?;

        let prior = self.active_world.clone();
        let next_generation = prior.generation.saturating_add(1);
        let receipt = seal_gate_receipt(GateReceiptInput {
            action: "promote",
            world_id: &prior.world_id,
            service_id: &candidate.service_id,
            from_generation: prior.generation,
            to_generation: next_generation,
            from_prolly_root_digest: &prior.prolly_root_digest,
            to_prolly_root_digest: &rebased.rebased_prolly_root_digest,
            extent_receipt_digest: &extent_receipt_digest,
            wasm_policy_receipt_digest: &wasm_policy_receipt_digest,
            shadow_rebase_receipt_digest: &rebased.shadow_receipt_digest,
            world_verification_digest: &world_verification_digest,
            reliability_slo_digest: &reliability_slo_digest,
        })?;

        // Every gate and canonical Preserves receipt succeeded: commit atomically.
        self.rollback_snapshot = Some(prior);
        self.active_world = ActiveWorldSnapshot {
            world_id: self.active_world.world_id.clone(),
            generation: next_generation,
            prolly_root_digest: rebased.rebased_prolly_root_digest,
            executable_extent_digest: candidate.candidate_extent_digest.clone(),
            spacewasm_module_digest: candidate.candidate_wasm_module_digest.clone(),
            catalog_ref: candidate.candidate_catalog_ref.clone(),
        };
        self.receipts.push(receipt.clone());
        Ok(receipt)
    }

    /// Evaluate post-promotion reliability SLO telemetry; if `reliability_port` denies (SLO
    /// regression), atomically roll back `self.active_world` to the retained pre-upgrade snapshot
    /// and return the canonical rollback receipt.
    ///
    /// Returns `Ok(None)` when the post-promotion SLO check remains healthy.
    ///
    /// # Errors
    /// Fails closed if rollback is triggered without a retained pre-upgrade snapshot or receipt
    /// storage is full.
    // r[impl aspen.w9.shadow_live_upgrade]
    pub fn evaluate_post_promotion_slo_or_rollback<RS>(
        &mut self,
        candidate: &ShadowUpgradeCandidate,
        rebased: &ShadowRebaseOutcome,
        reliability_port: &mut RS,
    ) -> Result<Option<ShadowUpgradeGateReceipt>, ShadowUpgradeGateError>
    where
        RS: ReliabilitySloPort,
    {
        if reliability_port.evaluate_slo(candidate, rebased).is_ok() {
            return Ok(None);
        }

        let Some(target) = self.rollback_snapshot.clone() else {
            return Err(ShadowUpgradeGateError::NoRollbackSnapshotAvailable);
        };
        target.validate()?;
        if self.receipts.len() >= MAX_SHADOW_UPGRADE_RECEIPTS {
            return Err(ShadowUpgradeGateError::ReceiptLimitExceeded {
                max: MAX_SHADOW_UPGRADE_RECEIPTS,
            });
        }

        let current = self.active_world.clone();
        let regression_digest = blake3::hash(
            format!("slo-regression:{}:{}:{}", current.world_id, candidate.service_id, current.generation).as_bytes(),
        )
        .to_hex()
        .to_string();

        let receipt = seal_gate_receipt(GateReceiptInput {
            action: "auto-rollback",
            world_id: &current.world_id,
            service_id: &candidate.service_id,
            from_generation: current.generation,
            to_generation: target.generation,
            from_prolly_root_digest: &current.prolly_root_digest,
            to_prolly_root_digest: &target.prolly_root_digest,
            extent_receipt_digest: &target.executable_extent_digest,
            wasm_policy_receipt_digest: &regression_digest,
            shadow_rebase_receipt_digest: &rebased.shadow_receipt_digest,
            world_verification_digest: &regression_digest,
            reliability_slo_digest: &regression_digest,
        })?;

        self.active_world = target;
        self.rollback_snapshot = None;
        self.receipts.push(receipt.clone());
        Ok(Some(receipt))
    }
}

/// Fail-closed verification of a [`ShadowUpgradeGateReceipt`].
///
/// # Errors
/// Returns [`ShadowUpgradeGateError`] on schema drift, digest tampering, or canonical Preserves
/// record mismatch.
pub fn verify_shadow_upgrade_gate_receipt(receipt: &ShadowUpgradeGateReceipt) -> Result<(), ShadowUpgradeGateError> {
    if receipt.schema != SHADOW_UPGRADE_GATE_SCHEMA_V1 {
        return Err(ShadowUpgradeGateError::UnsupportedSchema {
            schema: receipt.schema.clone(),
        });
    }
    validate_id("world_id", &receipt.world_id)?;
    validate_id("service_id", &receipt.service_id)?;
    validate_hex_64("from_prolly_root_digest", &receipt.from_prolly_root_digest)?;
    validate_hex_64("to_prolly_root_digest", &receipt.to_prolly_root_digest)?;
    validate_hex_64("extent_receipt_digest", &receipt.extent_receipt_digest)?;
    validate_hex_64("wasm_policy_receipt_digest", &receipt.wasm_policy_receipt_digest)?;
    validate_hex_64("shadow_rebase_receipt_digest", &receipt.shadow_rebase_receipt_digest)?;
    validate_hex_64("world_verification_digest", &receipt.world_verification_digest)?;
    validate_hex_64("reliability_slo_digest", &receipt.reliability_slo_digest)?;
    validate_hex_64("receipt_digest", &receipt.receipt_digest)?;

    let expected_digest = compute_receipt_digest(receipt);
    if receipt.receipt_digest != expected_digest {
        return Err(ShadowUpgradeGateError::ReceiptDigestMismatch {
            expected: expected_digest,
            actual: receipt.receipt_digest.clone(),
        });
    }
    let expected_record = encode_canonical_record(receipt)?;
    if receipt.canonical_record.bytes != expected_record.bytes
        || receipt.canonical_record.record_ref != expected_record.record_ref
    {
        return Err(ShadowUpgradeGateError::CanonicalEncodingFailed {
            reason: "canonical Preserves bytes or record_ref mismatch".to_string(),
        });
    }
    Ok(())
}

fn validate_candidate(candidate: &ShadowUpgradeCandidate) -> Result<(), ShadowUpgradeGateError> {
    validate_id("service_id", &candidate.service_id)?;
    validate_hex_64("base_prolly_root_digest", &candidate.base_prolly_root_digest)?;
    validate_hex_64("candidate_extent_digest", &candidate.candidate_extent_digest)?;
    validate_hex_64("candidate_wasm_module_digest", &candidate.candidate_wasm_module_digest)?;
    validate_id("candidate_catalog_ref", &candidate.candidate_catalog_ref)?;
    validate_id("migration_recipe_ref", &candidate.migration_recipe_ref)?;
    if candidate.rollback_recipe_ref.is_empty() {
        return Err(ShadowUpgradeGateError::MissingRollbackRecipe);
    }
    validate_id("rollback_recipe_ref", &candidate.rollback_recipe_ref)?;
    if candidate.test_evidence_ref.is_empty() {
        return Err(ShadowUpgradeGateError::MissingTestEvidence);
    }
    validate_id("test_evidence_ref", &candidate.test_evidence_ref)?;
    Ok(())
}

struct GateReceiptInput<'a> {
    action: &'a str,
    world_id: &'a str,
    service_id: &'a str,
    from_generation: u64,
    to_generation: u64,
    from_prolly_root_digest: &'a str,
    to_prolly_root_digest: &'a str,
    extent_receipt_digest: &'a str,
    wasm_policy_receipt_digest: &'a str,
    shadow_rebase_receipt_digest: &'a str,
    world_verification_digest: &'a str,
    reliability_slo_digest: &'a str,
}

fn seal_gate_receipt(input: GateReceiptInput<'_>) -> Result<ShadowUpgradeGateReceipt, ShadowUpgradeGateError> {
    let mut receipt = ShadowUpgradeGateReceipt {
        schema: SHADOW_UPGRADE_GATE_SCHEMA_V1.to_string(),
        action: input.action.to_string(),
        world_id: input.world_id.to_string(),
        service_id: input.service_id.to_string(),
        from_generation: input.from_generation,
        to_generation: input.to_generation,
        from_prolly_root_digest: input.from_prolly_root_digest.to_string(),
        to_prolly_root_digest: input.to_prolly_root_digest.to_string(),
        extent_receipt_digest: input.extent_receipt_digest.to_string(),
        wasm_policy_receipt_digest: input.wasm_policy_receipt_digest.to_string(),
        shadow_rebase_receipt_digest: input.shadow_rebase_receipt_digest.to_string(),
        world_verification_digest: input.world_verification_digest.to_string(),
        reliability_slo_digest: input.reliability_slo_digest.to_string(),
        receipt_digest: String::new(),
        canonical_record: molten_preserves_shell::CanonicalPreservesRecord {
            record_ref: String::new(),
            value: preserves::IOValue::symbol("pending"),
            bytes: Vec::new(),
        },
    };
    receipt.receipt_digest = compute_receipt_digest(&receipt);
    receipt.canonical_record = encode_canonical_record(&receipt)?;
    Ok(receipt)
}

fn compute_receipt_digest(receipt: &ShadowUpgradeGateReceipt) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(SHADOW_UPGRADE_GATE_DOMAIN_V1);
    update_field(&mut hasher, receipt.schema.as_bytes());
    update_field(&mut hasher, receipt.action.as_bytes());
    update_field(&mut hasher, receipt.world_id.as_bytes());
    update_field(&mut hasher, receipt.service_id.as_bytes());
    hasher.update(&receipt.from_generation.to_be_bytes());
    hasher.update(&receipt.to_generation.to_be_bytes());
    update_field(&mut hasher, receipt.from_prolly_root_digest.as_bytes());
    update_field(&mut hasher, receipt.to_prolly_root_digest.as_bytes());
    update_field(&mut hasher, receipt.extent_receipt_digest.as_bytes());
    update_field(&mut hasher, receipt.wasm_policy_receipt_digest.as_bytes());
    update_field(&mut hasher, receipt.shadow_rebase_receipt_digest.as_bytes());
    update_field(&mut hasher, receipt.world_verification_digest.as_bytes());
    update_field(&mut hasher, receipt.reliability_slo_digest.as_bytes());
    hasher.finalize().to_hex().to_string()
}

fn encode_canonical_record(
    receipt: &ShadowUpgradeGateReceipt,
) -> Result<molten_preserves_shell::CanonicalPreservesRecord, ShadowUpgradeGateError> {
    let value = molten_preserves_shell::record(SHADOW_UPGRADE_GATE_RECORD, vec![
        field("schema", molten_preserves_shell::string(&receipt.schema)),
        field("action", molten_preserves_shell::string(&receipt.action)),
        field("world-id", molten_preserves_shell::string(&receipt.world_id)),
        field("service-id", molten_preserves_shell::string(&receipt.service_id)),
        field("from-generation", preserves::IOValue::new(receipt.from_generation)),
        field("to-generation", preserves::IOValue::new(receipt.to_generation)),
        field("from-prolly-root-digest", molten_preserves_shell::string(&receipt.from_prolly_root_digest)),
        field("to-prolly-root-digest", molten_preserves_shell::string(&receipt.to_prolly_root_digest)),
        field("extent-receipt-digest", molten_preserves_shell::string(&receipt.extent_receipt_digest)),
        field("wasm-policy-receipt-digest", molten_preserves_shell::string(&receipt.wasm_policy_receipt_digest)),
        field(
            "shadow-rebase-receipt-digest",
            molten_preserves_shell::string(&receipt.shadow_rebase_receipt_digest),
        ),
        field("world-verification-digest", molten_preserves_shell::string(&receipt.world_verification_digest)),
        field("reliability-slo-digest", molten_preserves_shell::string(&receipt.reliability_slo_digest)),
        field("receipt-digest", molten_preserves_shell::string(&receipt.receipt_digest)),
    ]);
    molten_preserves_shell::bounded_keyed_canonical_preserves_record(
        SHADOW_UPGRADE_PRESERVES_CONTEXT,
        SHADOW_UPGRADE_GATE_RECORD,
        value,
        Some(MAX_SHADOW_UPGRADE_RECEIPT_BYTES),
    )
    .map_err(|err| ShadowUpgradeGateError::CanonicalEncodingFailed {
        reason: err.to_string(),
    })
}

fn field(name: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(name, vec![value])
}

fn update_field(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

fn validate_hex_64(field: &'static str, value: &str) -> Result<(), ShadowUpgradeGateError> {
    let is_valid =
        value.len() == BLAKE3_HEX_LEN && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_valid {
        return Err(ShadowUpgradeGateError::InvalidDigest {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_id(field: &'static str, value: &str) -> Result<(), ShadowUpgradeGateError> {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(ShadowUpgradeGateError::InvalidIdentifier {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(label: &str) -> String {
        blake3::hash(label.as_bytes()).to_hex().to_string()
    }

    struct StubExtent {
        admit: bool,
    }
    impl ExtentAdmissionPort for StubExtent {
        fn admit_extent(&mut self, _candidate: &ShadowUpgradeCandidate) -> Result<String, ShadowUpgradeGateError> {
            if self.admit {
                Ok(hex("extent-receipt-v2"))
            } else {
                Err(ShadowUpgradeGateError::ExtentAdmissionDenied {
                    reason: "W^X remeasurement failed".into(),
                })
            }
        }
    }

    struct StubWasmPolicy {
        admit: bool,
    }
    impl WasmPolicyPort for StubWasmPolicy {
        fn admit_wasm_policy(&mut self, _candidate: &ShadowUpgradeCandidate) -> Result<String, ShadowUpgradeGateError> {
            if self.admit {
                Ok(hex("wasm-policy-receipt-v2"))
            } else {
                Err(ShadowUpgradeGateError::WasmPolicyDenied {
                    reason: "capability blob:put not granted".into(),
                })
            }
        }
    }

    struct StubSpaceWasm {
        succeed: bool,
    }
    impl SpaceWasmShadowPort for StubSpaceWasm {
        fn rebase_in_shadow(
            &mut self,
            _active: &ActiveWorldSnapshot,
            _candidate: &ShadowUpgradeCandidate,
        ) -> Result<ShadowRebaseOutcome, ShadowUpgradeGateError> {
            if self.succeed {
                Ok(ShadowRebaseOutcome {
                    rebased_prolly_root_digest: hex("prolly-root-v2"),
                    shadow_receipt_digest: hex("shadow-rebase-v2"),
                })
            } else {
                Err(ShadowUpgradeGateError::ShadowRebaseFailed {
                    reason: "probe parity mismatch".into(),
                })
            }
        }
    }

    struct StubVerification {
        pass: bool,
    }
    impl WorldParityVerificationPort for StubVerification {
        fn verify_shadow_world(
            &mut self,
            _active: &ActiveWorldSnapshot,
            _candidate: &ShadowUpgradeCandidate,
            _rebased: &ShadowRebaseOutcome,
        ) -> Result<String, ShadowUpgradeGateError> {
            if self.pass {
                Ok(hex("world-verification-v2"))
            } else {
                Err(ShadowUpgradeGateError::WorldVerificationDenied {
                    reason: "crash-restart parity diverged".into(),
                })
            }
        }
    }

    struct StubReliability {
        healthy: bool,
    }
    impl ReliabilitySloPort for StubReliability {
        fn evaluate_slo(
            &mut self,
            _candidate: &ShadowUpgradeCandidate,
            _rebased: &ShadowRebaseOutcome,
        ) -> Result<String, ShadowUpgradeGateError> {
            if self.healthy {
                Ok(hex("reliability-slo-v2"))
            } else {
                Err(ShadowUpgradeGateError::ReliabilitySloDenied {
                    reason: "p99 latency regression exceeded threshold".into(),
                })
            }
        }
    }

    fn base_world() -> ActiveWorldSnapshot {
        ActiveWorldSnapshot {
            world_id: "world-prod-1".into(),
            generation: 5,
            prolly_root_digest: hex("prolly-root-v1"),
            executable_extent_digest: hex("extent-v1"),
            spacewasm_module_digest: hex("wasm-v1"),
            catalog_ref: "catalog/svc:v1".into(),
        }
    }

    fn valid_candidate() -> ShadowUpgradeCandidate {
        ShadowUpgradeCandidate {
            service_id: "svc-ledger".into(),
            base_world_generation: 5,
            base_prolly_root_digest: hex("prolly-root-v1"),
            candidate_extent_digest: hex("extent-v2"),
            candidate_wasm_module_digest: hex("wasm-v2"),
            candidate_catalog_ref: "catalog/svc:v2".into(),
            migration_recipe_ref: "storage-migration-recipe-v1:5-to-6".into(),
            rollback_recipe_ref: "storage-migration-rollback-v1:6-to-5".into(),
            test_evidence_ref: "shadow-replay-evidence:6".into(),
        }
    }

    #[test]
    // r[verify aspen.w9.shadow_live_upgrade]
    fn every_gate_denial_aborts_promotion_with_zero_active_world_mutation() -> Result<(), ShadowUpgradeGateError> {
        let mut coordinator = ShadowUpgradeCoordinator::new(base_world())?;
        let snapshot_before = coordinator.active_world().clone();
        let candidate = valid_candidate();

        // 1. Extent admission denied -> zero mutation.
        let err = coordinator.execute_shadow_upgrade(
            &candidate,
            &mut StubExtent { admit: false },
            &mut StubWasmPolicy { admit: true },
            &mut StubSpaceWasm { succeed: true },
            &mut StubVerification { pass: true },
            &mut StubReliability { healthy: true },
        );
        assert_eq!(
            err,
            Err(ShadowUpgradeGateError::ExtentAdmissionDenied {
                reason: "W^X remeasurement failed".into(),
            })
        );
        assert_eq!(coordinator.active_world(), &snapshot_before);
        assert!(coordinator.receipts().is_empty());

        // 2. Wasm policy denied -> zero mutation.
        let err = coordinator.execute_shadow_upgrade(
            &candidate,
            &mut StubExtent { admit: true },
            &mut StubWasmPolicy { admit: false },
            &mut StubSpaceWasm { succeed: true },
            &mut StubVerification { pass: true },
            &mut StubReliability { healthy: true },
        );
        assert_eq!(
            err,
            Err(ShadowUpgradeGateError::WasmPolicyDenied {
                reason: "capability blob:put not granted".into(),
            })
        );
        assert_eq!(coordinator.active_world(), &snapshot_before);
        assert!(coordinator.receipts().is_empty());

        // 3. SpaceWasm shadow rebase failed -> zero mutation.
        let err = coordinator.execute_shadow_upgrade(
            &candidate,
            &mut StubExtent { admit: true },
            &mut StubWasmPolicy { admit: true },
            &mut StubSpaceWasm { succeed: false },
            &mut StubVerification { pass: true },
            &mut StubReliability { healthy: true },
        );
        assert_eq!(
            err,
            Err(ShadowUpgradeGateError::ShadowRebaseFailed {
                reason: "probe parity mismatch".into(),
            })
        );
        assert_eq!(coordinator.active_world(), &snapshot_before);

        // 4. World verification denied -> zero mutation.
        let err = coordinator.execute_shadow_upgrade(
            &candidate,
            &mut StubExtent { admit: true },
            &mut StubWasmPolicy { admit: true },
            &mut StubSpaceWasm { succeed: true },
            &mut StubVerification { pass: false },
            &mut StubReliability { healthy: true },
        );
        assert_eq!(
            err,
            Err(ShadowUpgradeGateError::WorldVerificationDenied {
                reason: "crash-restart parity diverged".into(),
            })
        );
        assert_eq!(coordinator.active_world(), &snapshot_before);

        // 5. Reliability SLO regression denied -> zero mutation.
        let err = coordinator.execute_shadow_upgrade(
            &candidate,
            &mut StubExtent { admit: true },
            &mut StubWasmPolicy { admit: true },
            &mut StubSpaceWasm { succeed: true },
            &mut StubVerification { pass: true },
            &mut StubReliability { healthy: false },
        );
        assert_eq!(
            err,
            Err(ShadowUpgradeGateError::ReliabilitySloDenied {
                reason: "p99 latency regression exceeded threshold".into(),
            })
        );
        assert_eq!(coordinator.active_world(), &snapshot_before);
        assert!(coordinator.receipts().is_empty());
        Ok(())
    }

    #[test]
    // r[verify aspen.w9.shadow_live_upgrade]
    fn unanimous_gate_admission_promotes_atomically_and_auto_rolls_back_on_slo_regression()
    -> Result<(), ShadowUpgradeGateError> {
        let mut coordinator = ShadowUpgradeCoordinator::new(base_world())?;
        let candidate = valid_candidate();

        let receipt = coordinator.execute_shadow_upgrade(
            &candidate,
            &mut StubExtent { admit: true },
            &mut StubWasmPolicy { admit: true },
            &mut StubSpaceWasm { succeed: true },
            &mut StubVerification { pass: true },
            &mut StubReliability { healthy: true },
        )?;
        assert_eq!(receipt.action, "promote");
        assert_eq!(receipt.from_generation, 5);
        assert_eq!(receipt.to_generation, 6);
        assert_eq!(verify_shadow_upgrade_gate_receipt(&receipt), Ok(()));
        assert_eq!(coordinator.active_world().generation, 6);
        assert_eq!(coordinator.active_world().prolly_root_digest, hex("prolly-root-v2"));
        assert_eq!(coordinator.rollback_snapshot(), Some(&base_world()));

        let rebased = ShadowRebaseOutcome {
            rebased_prolly_root_digest: hex("prolly-root-v2"),
            shadow_receipt_digest: hex("shadow-rebase-v2"),
        };

        // Healthy post-promotion SLO check leaves upgraded world active.
        let healthy_check =
            coordinator.evaluate_post_promotion_slo_or_rollback(&candidate, &rebased, &mut StubReliability {
                healthy: true,
            })?;
        assert!(healthy_check.is_none());
        assert_eq!(coordinator.active_world().generation, 6);

        // Post-promotion SLO regression triggers deterministic atomic rollback to generation 5.
        let rollback =
            coordinator.evaluate_post_promotion_slo_or_rollback(&candidate, &rebased, &mut StubReliability {
                healthy: false,
            })?;
        let Some(rollback_receipt) = rollback else {
            return Err(ShadowUpgradeGateError::NoRollbackSnapshotAvailable);
        };
        assert_eq!(rollback_receipt.action, "auto-rollback");
        assert_eq!(rollback_receipt.from_generation, 6);
        assert_eq!(rollback_receipt.to_generation, 5);
        assert_eq!(verify_shadow_upgrade_gate_receipt(&rollback_receipt), Ok(()));
        assert_eq!(coordinator.active_world(), &base_world());
        assert!(coordinator.rollback_snapshot().is_none());
        assert_eq!(coordinator.receipts().len(), 2);

        // Tampered receipt fails verification.
        let mut tampered = receipt;
        tampered.to_generation = 99;
        assert!(matches!(
            verify_shadow_upgrade_gate_receipt(&tampered),
            Err(ShadowUpgradeGateError::ReceiptDigestMismatch { .. })
        ));
        Ok(())
    }
}
