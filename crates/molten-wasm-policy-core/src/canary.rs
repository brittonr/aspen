//! Pure `#![no_std]` Wasm shadow-upgrade admission gate (`r[aspen.w9.shadow_live_upgrade]`).
//!
//! Evaluates a candidate Wasm shadow live-upgrade artifact against explicit memory/fuel/capability
//! bounds and seals a deterministic BLAKE3 admission receipt. Fails closed on any denied
//! capability, memory overflow, zero fuel budget, profile drift, or malformed digest.

mod denial;
#[cfg(test)]
mod tests;

use alloc::string::ToString;

pub use denial::ShadowWasmPolicyError;

/// Canonical schema identifier for shadow Wasm upgrade admission receipts.
pub const SHADOW_WASM_ADMISSION_SCHEMA_V1: &str = "aspen.shadow-wasm-upgrade-admission.v1";

/// Domain-separation context for shadow Wasm admission digests.
pub const SHADOW_WASM_ADMISSION_DOMAIN_V1: &str = "aspen.shadow-wasm-upgrade-admission.v1";

/// Maximum capabilities declared or granted on one shadow Wasm upgrade candidate.
pub const MAX_SHADOW_WASM_CAPABILITIES: usize = 64;

/// Maximum identifier byte length for world/profile/capability names.
pub const MAX_SHADOW_WASM_ID_BYTES: usize = 128;

const BLAKE3_HEX_LEN: usize = 64;

/// Candidate Wasm module and capability surface proposed for a shadow live upgrade.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowWasmUpgradeCandidate {
    pub declared_world: alloc::string::String,
    pub declared_profile_id: alloc::string::String,
    pub target_extent_digest: alloc::string::String,
    pub spacewasm_module_digest: alloc::string::String,
    pub memory_pages: u32,
    pub max_memory_pages: u32,
    pub fuel_budget: u64,
    pub required_capabilities: alloc::vec::Vec<alloc::string::String>,
    pub granted_capabilities: alloc::vec::Vec<alloc::string::String>,
}

/// Deterministic, `#![no_std]`-verifiable policy admission receipt for a shadow Wasm upgrade.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowWasmAdmissionReceipt {
    pub schema: alloc::string::String,
    pub declared_world: alloc::string::String,
    pub declared_profile_id: alloc::string::String,
    pub target_extent_digest: alloc::string::String,
    pub spacewasm_module_digest: alloc::string::String,
    pub memory_pages: u32,
    pub max_memory_pages: u32,
    pub fuel_budget: u64,
    pub admitted_capabilities: alloc::vec::Vec<alloc::string::String>,
    pub receipt_digest: alloc::string::String,
}

/// Evaluate a [`ShadowWasmUpgradeCandidate`] against `expected_profile_id` and explicit bounds.
///
/// Order-independent across `required_capabilities` and `granted_capabilities`.
///
/// # Errors
/// Fails closed with exact [`ShadowWasmPolicyError`] variants on any policy, capability, memory,
/// fuel, or digest violation.
// r[impl aspen.w9.shadow_live_upgrade]
pub fn admit_shadow_wasm_upgrade(
    candidate: &ShadowWasmUpgradeCandidate,
    expected_profile_id: &str,
) -> Result<ShadowWasmAdmissionReceipt, ShadowWasmPolicyError> {
    validate_identifier("declared_world", &candidate.declared_world)?;
    validate_identifier("declared_profile_id", &candidate.declared_profile_id)?;
    validate_identifier("expected_profile_id", expected_profile_id)?;
    if candidate.declared_profile_id != expected_profile_id {
        return Err(ShadowWasmPolicyError::ProfileMismatch {
            expected: expected_profile_id.to_string(),
            declared: candidate.declared_profile_id.clone(),
        });
    }
    validate_hex_64("target_extent_digest", &candidate.target_extent_digest)?;
    validate_hex_64("spacewasm_module_digest", &candidate.spacewasm_module_digest)?;
    if candidate.max_memory_pages == 0 || candidate.memory_pages > candidate.max_memory_pages {
        return Err(ShadowWasmPolicyError::MemoryPagesExceeded {
            requested: candidate.memory_pages,
            limit: candidate.max_memory_pages,
        });
    }
    if candidate.fuel_budget == 0 {
        return Err(ShadowWasmPolicyError::ZeroFuelBudget);
    }
    let admitted_capabilities = admit_capabilities(candidate)?;
    let mut receipt = ShadowWasmAdmissionReceipt {
        schema: SHADOW_WASM_ADMISSION_SCHEMA_V1.to_string(),
        declared_world: candidate.declared_world.clone(),
        declared_profile_id: candidate.declared_profile_id.clone(),
        target_extent_digest: candidate.target_extent_digest.clone(),
        spacewasm_module_digest: candidate.spacewasm_module_digest.clone(),
        memory_pages: candidate.memory_pages,
        max_memory_pages: candidate.max_memory_pages,
        fuel_budget: candidate.fuel_budget,
        admitted_capabilities,
        receipt_digest: alloc::string::String::new(),
    };
    receipt.receipt_digest = compute_receipt_digest(&receipt);
    Ok(receipt)
}

fn admit_capabilities(
    candidate: &ShadowWasmUpgradeCandidate,
) -> Result<alloc::vec::Vec<alloc::string::String>, ShadowWasmPolicyError> {
    if candidate.required_capabilities.len() > MAX_SHADOW_WASM_CAPABILITIES {
        return Err(ShadowWasmPolicyError::CapabilityCountExceeded {
            field: "required_capabilities",
            count: candidate.required_capabilities.len(),
            max: MAX_SHADOW_WASM_CAPABILITIES,
        });
    }
    if candidate.granted_capabilities.len() > MAX_SHADOW_WASM_CAPABILITIES {
        return Err(ShadowWasmPolicyError::CapabilityCountExceeded {
            field: "granted_capabilities",
            count: candidate.granted_capabilities.len(),
            max: MAX_SHADOW_WASM_CAPABILITIES,
        });
    }

    let mut granted = alloc::collections::BTreeSet::new();
    for cap in &candidate.granted_capabilities {
        validate_identifier("granted_capability", cap)?;
        granted.insert(cap.as_str());
    }

    let mut required = alloc::collections::BTreeSet::new();
    for cap in &candidate.required_capabilities {
        validate_identifier("required_capability", cap)?;
        if !granted.contains(cap.as_str()) {
            return Err(ShadowWasmPolicyError::CapabilityNotGranted {
                capability: cap.clone(),
            });
        }
        required.insert(cap.clone());
    }
    Ok(required.into_iter().collect())
}

/// Fail-closed verification of a [`ShadowWasmAdmissionReceipt`].
///
/// # Errors
/// Returns [`ShadowWasmPolicyError`] on schema drift, invalid fields, or receipt digest tampering.
pub fn verify_shadow_wasm_admission(receipt: &ShadowWasmAdmissionReceipt) -> Result<(), ShadowWasmPolicyError> {
    if receipt.schema != SHADOW_WASM_ADMISSION_SCHEMA_V1 {
        return Err(ShadowWasmPolicyError::UnsupportedSchema {
            schema: receipt.schema.clone(),
        });
    }
    validate_identifier("declared_world", &receipt.declared_world)?;
    validate_identifier("declared_profile_id", &receipt.declared_profile_id)?;
    validate_hex_64("target_extent_digest", &receipt.target_extent_digest)?;
    validate_hex_64("spacewasm_module_digest", &receipt.spacewasm_module_digest)?;
    validate_hex_64("receipt_digest", &receipt.receipt_digest)?;
    if receipt.max_memory_pages == 0 || receipt.memory_pages > receipt.max_memory_pages {
        return Err(ShadowWasmPolicyError::MemoryPagesExceeded {
            requested: receipt.memory_pages,
            limit: receipt.max_memory_pages,
        });
    }
    if receipt.fuel_budget == 0 {
        return Err(ShadowWasmPolicyError::ZeroFuelBudget);
    }
    if receipt.admitted_capabilities.len() > MAX_SHADOW_WASM_CAPABILITIES {
        return Err(ShadowWasmPolicyError::CapabilityCountExceeded {
            field: "admitted_capabilities",
            count: receipt.admitted_capabilities.len(),
            max: MAX_SHADOW_WASM_CAPABILITIES,
        });
    }
    let expected = compute_receipt_digest(receipt);
    if receipt.receipt_digest != expected {
        return Err(ShadowWasmPolicyError::ReceiptDigestMismatch {
            expected,
            actual: receipt.receipt_digest.clone(),
        });
    }
    Ok(())
}

fn compute_receipt_digest(receipt: &ShadowWasmAdmissionReceipt) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new_derive_key(SHADOW_WASM_ADMISSION_DOMAIN_V1);
    update_field(&mut hasher, receipt.schema.as_bytes());
    update_field(&mut hasher, receipt.declared_world.as_bytes());
    update_field(&mut hasher, receipt.declared_profile_id.as_bytes());
    update_field(&mut hasher, receipt.target_extent_digest.as_bytes());
    update_field(&mut hasher, receipt.spacewasm_module_digest.as_bytes());
    hasher.update(&receipt.memory_pages.to_be_bytes());
    hasher.update(&receipt.max_memory_pages.to_be_bytes());
    hasher.update(&receipt.fuel_budget.to_be_bytes());
    hasher.update(&(receipt.admitted_capabilities.len() as u64).to_be_bytes());
    for cap in &receipt.admitted_capabilities {
        update_field(&mut hasher, cap.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

fn update_field(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

fn validate_hex_64(field: &'static str, value: &str) -> Result<(), ShadowWasmPolicyError> {
    let is_valid =
        value.len() == BLAKE3_HEX_LEN && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_valid {
        return Err(ShadowWasmPolicyError::InvalidDigest {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_identifier(field: &'static str, value: &str) -> Result<(), ShadowWasmPolicyError> {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_SHADOW_WASM_ID_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(ShadowWasmPolicyError::InvalidIdentifier {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}
