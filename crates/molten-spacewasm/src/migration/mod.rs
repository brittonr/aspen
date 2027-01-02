//! Shadow-rebased live Wasm actor upgrade verification over
//! [`crate::wasmtime_host::WasmtimeEffectHost`] (`r[aspen.w9.shadow_live_upgrade]`).
//!
//! Instantiates a candidate Wasm module in an isolated shadow host, rebases captured live linear
//! memory state into the shadow world, executes a deterministic verification probe under strict
//! capability/fuel/memory limits, and emits a BLAKE3-sealed [`ShadowWasmRebaseReceipt`] without
//! mutating the active actor snapshot.

use crate::guest_sdk::EffectBackend;

#[cfg(test)]
mod tests;

/// Canonical schema identifier for SpaceWasm shadow-rebase verification receipts.
pub const SHADOW_WASM_REBASE_SCHEMA_V1: &str = "aspen.spacewasm-shadow-rebase.v1";

/// Domain-separation context for deterministic shadow-rebase receipt digests.
pub const SHADOW_WASM_REBASE_DOMAIN_V1: &str = "aspen.spacewasm-shadow-rebase.v1";

const BLAKE3_HEX_LEN: usize = 64;
const MAX_ID_BYTES: usize = 128;

/// Exact typed fail-closed errors for shadow Wasm live-upgrade rebasing.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ShadowRebaseError {
    InvalidIdentifier { field: &'static str, value: String },
    InvalidDigest { field: &'static str, value: String },
    CandidateModuleDigestMismatch { declared: String, actual: String },
    MemoryBoundsExceeded { source_pages: u32, max_pages: u32 },
    ShadowHostRejected { reason: String },
    ParityMismatch { expected_return: i64, observed_return: i64 },
    ReceiptDigestMismatch { expected: String, actual: String },
}

impl std::fmt::Display for ShadowRebaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidIdentifier { field, value } => write!(f, "invalid {field} '{value}'"),
            Self::InvalidDigest { field, value } => {
                write!(f, "{field} must be a 64-char lowercase hex BLAKE3 digest, got '{value}'")
            }
            Self::CandidateModuleDigestMismatch { declared, actual } => {
                write!(f, "candidate Wasm module digest mismatch: declared {declared}, actual {actual}")
            }
            Self::MemoryBoundsExceeded {
                source_pages,
                max_pages,
            } => write!(f, "source actor linear memory {source_pages} pages exceeds shadow limit {max_pages}"),
            Self::ShadowHostRejected { reason } => write!(f, "shadow Wasm host execution failed: {reason}"),
            Self::ParityMismatch {
                expected_return,
                observed_return,
            } => {
                write!(f, "shadow probe return value mismatch: expected {expected_return}, observed {observed_return}")
            }
            Self::ReceiptDigestMismatch { expected, actual } => {
                write!(f, "shadow Wasm rebase receipt_digest mismatch: expected {expected}, actual {actual}")
            }
        }
    }
}

impl std::error::Error for ShadowRebaseError {}

/// Inputs for verifying a live actor upgrade inside an isolated shadow Wasmtime host.
pub struct ShadowWasmRebaseRequest<'a> {
    pub shadow_actor_id: &'a str,
    pub target_arch: crate::wasmtime_host::PortableArch,
    pub source_snapshot: &'a crate::wasmtime_host::PortableActorSnapshotV1,
    pub source_prolly_root_digest: &'a str,
    pub candidate_wasm_bytes: &'a [u8],
    pub declared_candidate_module_digest: &'a str,
    pub allowed_capabilities: &'a [crate::guest_sdk::EffectCapability],
    pub limits: crate::wasmtime_host::WasmtimeHostLimits,
    pub probe_export: &'a str,
    pub probe_arg: i64,
    pub expected_probe_return: i64,
}

/// Deterministic receipt proving live actor state was rebased and verified in a shadow Wasm world.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowWasmRebaseReceipt {
    pub schema: String,
    pub shadow_actor_id: String,
    pub source_snapshot_digest: String,
    pub source_prolly_root_digest: String,
    pub candidate_module_digest: String,
    pub rebased_memory_digest: String,
    pub rebased_prolly_root_digest: String,
    pub probe_return_value: i64,
    pub fuel_consumed: u64,
    pub receipt_digest: String,
}

/// Rebase `request.source_snapshot` onto `request.candidate_wasm_bytes` inside an isolated shadow
/// [`WasmtimeEffectHost`] and verify deterministic probe parity without mutating the source
/// snapshot.
///
/// # Errors
/// Fails closed on malformed digests, candidate module digest mismatch, snapshot tampering, memory
/// or fuel limit violations, denied capabilities, or probe parity mismatch.
// r[impl aspen.w9.shadow_live_upgrade]
pub fn execute_shadow_wasm_rebase<B: EffectBackend + 'static>(
    request: &ShadowWasmRebaseRequest<'_>,
    shadow_backend: B,
) -> Result<ShadowWasmRebaseReceipt, ShadowRebaseError> {
    let actual_module_digest = validate_rebase_request(request)?;

    let wire_bytes = request.source_snapshot.to_canonical_bytes().map_err(map_host_err)?;
    let verified_source = crate::wasmtime_host::PortableActorSnapshotV1::from_canonical_bytes(
        &wire_bytes,
        request.limits.max_memory_pages,
    )
    .map_err(map_host_err)?;

    let mut shadow_host = crate::wasmtime_host::WasmtimeEffectHost::new(
        crate::wasmtime_host::ActorInstanceSpec {
            actor_id: request.shadow_actor_id,
            host_arch: request.target_arch,
            wasm_bytes: request.candidate_wasm_bytes,
            allowed_capabilities: request.allowed_capabilities,
            limits: request.limits,
        },
        shadow_backend,
    )
    .map_err(map_host_err)?;

    shadow_host.write_linear_memory(0, &verified_source.linear_memory).map_err(map_host_err)?;

    let (observed_return, fuel_consumed) =
        shadow_host.call_export_i64(request.probe_export, request.probe_arg).map_err(map_host_err)?;

    if observed_return != request.expected_probe_return {
        return Err(ShadowRebaseError::ParityMismatch {
            expected_return: request.expected_probe_return,
            observed_return,
        });
    }

    let rebased_snapshot = shadow_host.snapshot().map_err(map_host_err)?;
    let rebased_prolly_root_digest = derive_rebased_prolly_root(RebaseRootInput {
        source_prolly_root_digest: request.source_prolly_root_digest,
        candidate_module_digest: &actual_module_digest,
        rebased_memory_digest: &rebased_snapshot.linear_memory_blake3,
    });

    let mut receipt = ShadowWasmRebaseReceipt {
        schema: SHADOW_WASM_REBASE_SCHEMA_V1.to_string(),
        shadow_actor_id: request.shadow_actor_id.to_string(),
        source_snapshot_digest: verified_source.snapshot_digest,
        source_prolly_root_digest: request.source_prolly_root_digest.to_string(),
        candidate_module_digest: actual_module_digest,
        rebased_memory_digest: rebased_snapshot.linear_memory_blake3,
        rebased_prolly_root_digest,
        probe_return_value: observed_return,
        fuel_consumed,
        receipt_digest: String::new(),
    };
    receipt.receipt_digest = compute_receipt_digest(&receipt);
    debug_assert_eq!(receipt.probe_return_value, request.expected_probe_return);
    debug_assert_eq!(receipt.receipt_digest.len(), BLAKE3_HEX_LEN);
    Ok(receipt)
}

fn validate_rebase_request(request: &ShadowWasmRebaseRequest<'_>) -> Result<String, ShadowRebaseError> {
    validate_id(molten_preserves_shell::FieldLabel("shadow_actor_id"), request.shadow_actor_id)?;
    validate_id(molten_preserves_shell::FieldLabel("probe_export"), request.probe_export)?;
    validate_hex_64(
        molten_preserves_shell::FieldLabel("source_prolly_root_digest"),
        request.source_prolly_root_digest,
    )?;
    validate_hex_64(
        molten_preserves_shell::FieldLabel("declared_candidate_module_digest"),
        request.declared_candidate_module_digest,
    )?;
    if request.source_snapshot.linear_memory_pages > request.limits.max_memory_pages {
        return Err(ShadowRebaseError::MemoryBoundsExceeded {
            source_pages: request.source_snapshot.linear_memory_pages,
            max_pages: request.limits.max_memory_pages,
        });
    }
    let actual_module_digest = blake3::hash(request.candidate_wasm_bytes).to_hex().to_string();
    if actual_module_digest != request.declared_candidate_module_digest {
        return Err(ShadowRebaseError::CandidateModuleDigestMismatch {
            declared: request.declared_candidate_module_digest.to_string(),
            actual: actual_module_digest,
        });
    }
    debug_assert_eq!(actual_module_digest.len(), BLAKE3_HEX_LEN);
    debug_assert!(request.source_snapshot.linear_memory_pages <= request.limits.max_memory_pages);
    Ok(actual_module_digest)
}

/// Fail-closed verification of a [`ShadowWasmRebaseReceipt`].
///
/// # Errors
/// Returns [`ShadowRebaseError`] on digest mismatch or malformed fields.
pub fn verify_shadow_wasm_rebase_receipt(receipt: &ShadowWasmRebaseReceipt) -> Result<(), ShadowRebaseError> {
    validate_id(molten_preserves_shell::FieldLabel("shadow_actor_id"), &receipt.shadow_actor_id)?;
    validate_hex_64(
        molten_preserves_shell::FieldLabel("source_prolly_root_digest"),
        &receipt.source_prolly_root_digest,
    )?;
    validate_hex_64(molten_preserves_shell::FieldLabel("candidate_module_digest"), &receipt.candidate_module_digest)?;
    validate_hex_64(
        molten_preserves_shell::FieldLabel("rebased_prolly_root_digest"),
        &receipt.rebased_prolly_root_digest,
    )?;
    validate_hex_64(molten_preserves_shell::FieldLabel("receipt_digest"), &receipt.receipt_digest)?;
    let expected = compute_receipt_digest(receipt);
    if receipt.receipt_digest != expected {
        return Err(ShadowRebaseError::ReceiptDigestMismatch {
            expected,
            actual: receipt.receipt_digest.clone(),
        });
    }
    debug_assert_eq!(receipt.receipt_digest, expected);
    debug_assert_eq!(expected.len(), BLAKE3_HEX_LEN);
    Ok(())
}

struct RebaseRootInput<'a> {
    source_prolly_root_digest: &'a str,
    candidate_module_digest: &'a str,
    rebased_memory_digest: &'a str,
}

fn derive_rebased_prolly_root(input: RebaseRootInput<'_>) -> String {
    let mut hasher = blake3::Hasher::new_derive_key("aspen.shadow-rebase-prolly-root.v1");
    update_field(&mut hasher, input.source_prolly_root_digest.as_bytes());
    update_field(&mut hasher, input.candidate_module_digest.as_bytes());
    update_field(&mut hasher, input.rebased_memory_digest.as_bytes());
    hasher.finalize().to_hex().to_string()
}

fn compute_receipt_digest(receipt: &ShadowWasmRebaseReceipt) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(SHADOW_WASM_REBASE_DOMAIN_V1);
    update_field(&mut hasher, receipt.schema.as_bytes());
    update_field(&mut hasher, receipt.shadow_actor_id.as_bytes());
    update_field(&mut hasher, receipt.source_snapshot_digest.as_bytes());
    update_field(&mut hasher, receipt.source_prolly_root_digest.as_bytes());
    update_field(&mut hasher, receipt.candidate_module_digest.as_bytes());
    update_field(&mut hasher, receipt.rebased_memory_digest.as_bytes());
    update_field(&mut hasher, receipt.rebased_prolly_root_digest.as_bytes());
    hasher.update(&receipt.probe_return_value.to_be_bytes());
    hasher.update(&receipt.fuel_consumed.to_be_bytes());
    hasher.finalize().to_hex().to_string()
}

fn update_field(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

fn map_host_err(err: crate::wasmtime_host::WasmtimeHostError) -> ShadowRebaseError {
    ShadowRebaseError::ShadowHostRejected {
        reason: err.to_string(),
    }
}

fn validate_hex_64(field: molten_preserves_shell::FieldLabel<'static>, value: &str) -> Result<(), ShadowRebaseError> {
    let is_valid =
        value.len() == BLAKE3_HEX_LEN && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_valid {
        return Err(ShadowRebaseError::InvalidDigest {
            field: field.0,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_id(field: molten_preserves_shell::FieldLabel<'static>, value: &str) -> Result<(), ShadowRebaseError> {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(ShadowRebaseError::InvalidIdentifier {
            field: field.0,
            value: value.to_string(),
        });
    }
    Ok(())
}
