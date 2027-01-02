const SHADOW_UPGRADE_PRESERVES_CONTEXT: &str = "onixresearch.molten.world-verification.shadow-upgrade.v1";
const MAX_SHADOW_UPGRADE_RECEIPT_BYTES: usize = 524_288;
const MAX_ID_BYTES: usize = 128;
const BLAKE3_HEX_LEN: usize = 64;

/// Fail-closed verification of a `ShadowUpgradeGateReceipt`.
///
/// # Errors
/// Returns `ShadowUpgradeGateError` on schema drift, digest tampering, or canonical Preserves
/// record mismatch.
pub fn verify_shadow_upgrade_gate_receipt(
    receipt: &super::types::ShadowUpgradeGateReceipt,
) -> Result<(), super::types::ShadowUpgradeGateError> {
    if receipt.schema != super::SHADOW_UPGRADE_GATE_SCHEMA_V1 {
        return Err(super::types::ShadowUpgradeGateError::UnsupportedSchema {
            schema: receipt.schema.clone(),
        });
    }
    for (field, value) in [
        ("world_id", receipt.world_id.as_str()),
        ("service_id", receipt.service_id.as_str()),
    ] {
        validate_id(NamedField { field, value })?;
    }
    for (field, value) in [
        ("from_prolly_root_digest", receipt.from_prolly_root_digest.as_str()),
        ("to_prolly_root_digest", receipt.to_prolly_root_digest.as_str()),
        ("extent_receipt_digest", receipt.extent_receipt_digest.as_str()),
        ("wasm_policy_receipt_digest", receipt.wasm_policy_receipt_digest.as_str()),
        ("shadow_rebase_receipt_digest", receipt.shadow_rebase_receipt_digest.as_str()),
        ("world_verification_digest", receipt.world_verification_digest.as_str()),
        ("reliability_slo_digest", receipt.reliability_slo_digest.as_str()),
        ("receipt_digest", receipt.receipt_digest.as_str()),
    ] {
        validate_hex_64(NamedField { field, value })?;
    }

    let expected_digest = compute_record_digest(receipt);
    if receipt.receipt_digest != expected_digest {
        return Err(super::types::ShadowUpgradeGateError::ReceiptDigestMismatch {
            expected: expected_digest,
            actual: receipt.receipt_digest.clone(),
        });
    }
    let expected_record = encode_canonical_record(receipt)?;
    if receipt.canonical_record.bytes != expected_record.bytes
        || receipt.canonical_record.record_ref != expected_record.record_ref
    {
        return Err(super::types::ShadowUpgradeGateError::CanonicalEncodingFailed {
            reason: "canonical Preserves bytes or record_ref mismatch".to_string(),
        });
    }
    debug_assert_eq!(receipt.schema, super::SHADOW_UPGRADE_GATE_SCHEMA_V1);
    debug_assert_eq!(receipt.receipt_digest, expected_digest);
    Ok(())
}

pub(super) fn validate_candidate(
    candidate: &super::types::ShadowUpgradeCandidate,
) -> Result<(), super::types::ShadowUpgradeGateError> {
    validate_id(NamedField {
        field: "service_id",
        value: &candidate.service_id,
    })?;
    for (field, value) in [
        ("base_prolly_root_digest", candidate.base_prolly_root_digest.as_str()),
        ("candidate_extent_digest", candidate.candidate_extent_digest.as_str()),
        ("candidate_wasm_module_digest", candidate.candidate_wasm_module_digest.as_str()),
    ] {
        validate_hex_64(NamedField { field, value })?;
    }
    validate_id(NamedField {
        field: "candidate_catalog_ref",
        value: &candidate.candidate_catalog_ref,
    })?;
    validate_id(NamedField {
        field: "migration_recipe_ref",
        value: &candidate.migration_recipe_ref,
    })?;
    if candidate.rollback_recipe_ref.is_empty() {
        return Err(super::types::ShadowUpgradeGateError::MissingRollbackRecipe);
    }
    validate_id(NamedField {
        field: "rollback_recipe_ref",
        value: &candidate.rollback_recipe_ref,
    })?;
    if candidate.test_evidence_ref.is_empty() {
        return Err(super::types::ShadowUpgradeGateError::MissingTestEvidence);
    }
    validate_id(NamedField {
        field: "test_evidence_ref",
        value: &candidate.test_evidence_ref,
    })?;
    debug_assert!(!candidate.rollback_recipe_ref.is_empty());
    debug_assert!(!candidate.test_evidence_ref.is_empty());
    Ok(())
}

pub(super) struct GateRecordInput<'a> {
    pub(super) action: &'a str,
    pub(super) world_id: &'a str,
    pub(super) service_id: &'a str,
    pub(super) from_generation: u64,
    pub(super) to_generation: u64,
    pub(super) from_prolly_root_digest: &'a str,
    pub(super) to_prolly_root_digest: &'a str,
    pub(super) extent_receipt_digest: &'a str,
    pub(super) wasm_policy_receipt_digest: &'a str,
    pub(super) shadow_rebase_receipt_digest: &'a str,
    pub(super) world_verification_digest: &'a str,
    pub(super) reliability_slo_digest: &'a str,
}

pub(super) fn seal_gate_record(
    input: GateRecordInput<'_>,
) -> Result<super::types::ShadowUpgradeGateReceipt, super::types::ShadowUpgradeGateError> {
    let mut receipt = super::types::ShadowUpgradeGateReceipt {
        schema: super::SHADOW_UPGRADE_GATE_SCHEMA_V1.to_string(),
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
        canonical_record: molten_preserves_shell::CanonicalRecord {
            record_ref: String::new(),
            value: preserves::IOValue::symbol("pending"),
            bytes: Vec::new(),
        },
    };
    receipt.receipt_digest = compute_record_digest(&receipt);
    receipt.canonical_record = encode_canonical_record(&receipt)?;
    debug_assert_eq!(receipt.receipt_digest.len(), BLAKE3_HEX_LEN);
    debug_assert!(!receipt.canonical_record.bytes.is_empty());
    Ok(receipt)
}

fn compute_record_digest(receipt: &super::types::ShadowUpgradeGateReceipt) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(super::SHADOW_UPGRADE_GATE_DOMAIN_V1);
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
    receipt: &super::types::ShadowUpgradeGateReceipt,
) -> Result<molten_preserves_shell::CanonicalRecord, super::types::ShadowUpgradeGateError> {
    let value = molten_preserves_shell::record(super::SHADOW_UPGRADE_GATE_RECORD, vec![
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
    let limit_bytes = u64::try_from(MAX_SHADOW_UPGRADE_RECEIPT_BYTES).map_err(|_| {
        super::types::ShadowUpgradeGateError::CanonicalEncodingFailed {
            reason: String::from("shadow upgrade receipt byte limit overflow"),
        }
    })?;
    debug_assert!(!receipt.schema.is_empty());
    debug_assert!(!receipt.receipt_digest.is_empty());
    molten_preserves_shell::bounded_keyed_canonical_record(
        molten_preserves_shell::KeyedRecordScope {
            context: SHADOW_UPGRADE_PRESERVES_CONTEXT,
            kind: super::SHADOW_UPGRADE_GATE_RECORD,
        },
        value,
        Some(limit_bytes),
    )
    .map_err(|err| super::types::ShadowUpgradeGateError::CanonicalEncodingFailed {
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

pub(super) struct NamedField<'a> {
    pub(super) field: &'static str,
    pub(super) value: &'a str,
}

pub(super) fn validate_hex_64(input: NamedField<'_>) -> Result<(), super::types::ShadowUpgradeGateError> {
    let is_valid = input.value.len() == BLAKE3_HEX_LEN
        && input.value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_valid {
        return Err(super::types::ShadowUpgradeGateError::InvalidDigest {
            field: input.field,
            value: input.value.to_string(),
        });
    }
    Ok(())
}

pub(super) fn validate_id(input: NamedField<'_>) -> Result<(), super::types::ShadowUpgradeGateError> {
    let is_valid = !input.value.is_empty()
        && input.value.len() <= MAX_ID_BYTES
        && input
            .value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(super::types::ShadowUpgradeGateError::InvalidIdentifier {
            field: input.field,
            value: input.value.to_string(),
        });
    }
    Ok(())
}
