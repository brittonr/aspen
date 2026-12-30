//! Shadow-rebased live Wasm actor upgrade verification over
//! [`crate::wasmtime_host::WasmtimeEffectHost`] (`r[aspen.w9.shadow_live_upgrade]`).
//!
//! Instantiates a candidate Wasm module in an isolated shadow host, rebases captured live linear
//! memory state into the shadow world, executes a deterministic verification probe under strict
//! capability/fuel/memory limits, and emits a BLAKE3-sealed [`ShadowWasmRebaseReceipt`] without
//! mutating the active actor snapshot.

use crate::guest_sdk::EffectBackend;

/// Canonical schema identifier for SpaceWasm shadow-rebase verification receipts.
pub const SHADOW_WASM_REBASE_SCHEMA_V1: &str = "aspen.spacewasm-shadow-rebase.v1";

/// Domain-separation context for deterministic shadow-rebase receipt digests.
pub const SHADOW_WASM_REBASE_DOMAIN_V1: &str = "aspen.spacewasm-shadow-rebase.v1";

const BLAKE3_HEX_LEN: usize = 64;
const MAX_ID_BYTES: usize = 128;

/// Exact typed fail-closed errors for shadow Wasm live-upgrade rebasing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ShadowRebaseError {
    InvalidIdentifier { field: &'static str, value: String },
    InvalidDigest { field: &'static str, value: String },
    CandidateModuleDigestMismatch { declared: String, actual: String },
    MemoryBoundsExceeded { source_pages: u32, limit_pages: u32 },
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
                limit_pages,
            } => write!(f, "source actor linear memory {source_pages} pages exceeds shadow limit {limit_pages}"),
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
    validate_id("shadow_actor_id", request.shadow_actor_id)?;
    validate_id("probe_export", request.probe_export)?;
    validate_hex_64("source_prolly_root_digest", request.source_prolly_root_digest)?;
    validate_hex_64("declared_candidate_module_digest", request.declared_candidate_module_digest)?;

    if request.source_snapshot.linear_memory_pages > request.limits.max_memory_pages {
        return Err(ShadowRebaseError::MemoryBoundsExceeded {
            source_pages: request.source_snapshot.linear_memory_pages,
            limit_pages: request.limits.max_memory_pages,
        });
    }

    let actual_module_digest = blake3::hash(request.candidate_wasm_bytes).to_hex().to_string();
    if actual_module_digest != request.declared_candidate_module_digest {
        return Err(ShadowRebaseError::CandidateModuleDigestMismatch {
            declared: request.declared_candidate_module_digest.to_string(),
            actual: actual_module_digest,
        });
    }

    // Verify source snapshot canonical integrity fail-closed before rebasing its state.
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

    // Rebase live linear memory prefix into the isolated shadow host.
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
    let rebased_prolly_root_digest = derive_rebased_prolly_root(
        request.source_prolly_root_digest,
        &actual_module_digest,
        &rebased_snapshot.linear_memory_blake3,
    );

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
    Ok(receipt)
}

/// Fail-closed verification of a [`ShadowWasmRebaseReceipt`].
///
/// # Errors
/// Returns [`ShadowRebaseError`] on digest mismatch or malformed fields.
pub fn verify_shadow_wasm_rebase_receipt(receipt: &ShadowWasmRebaseReceipt) -> Result<(), ShadowRebaseError> {
    validate_id("shadow_actor_id", &receipt.shadow_actor_id)?;
    validate_hex_64("source_prolly_root_digest", &receipt.source_prolly_root_digest)?;
    validate_hex_64("candidate_module_digest", &receipt.candidate_module_digest)?;
    validate_hex_64("rebased_prolly_root_digest", &receipt.rebased_prolly_root_digest)?;
    validate_hex_64("receipt_digest", &receipt.receipt_digest)?;
    let expected = compute_receipt_digest(receipt);
    if receipt.receipt_digest != expected {
        return Err(ShadowRebaseError::ReceiptDigestMismatch {
            expected,
            actual: receipt.receipt_digest.clone(),
        });
    }
    Ok(())
}

fn derive_rebased_prolly_root(
    source_prolly_root_digest: &str,
    candidate_module_digest: &str,
    rebased_memory_digest: &str,
) -> String {
    let mut hasher = blake3::Hasher::new_derive_key("aspen.shadow-rebase-prolly-root.v1");
    update_field(&mut hasher, source_prolly_root_digest.as_bytes());
    update_field(&mut hasher, candidate_module_digest.as_bytes());
    update_field(&mut hasher, rebased_memory_digest.as_bytes());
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

fn validate_hex_64(field: &'static str, value: &str) -> Result<(), ShadowRebaseError> {
    let is_valid =
        value.len() == BLAKE3_HEX_LEN && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_valid {
        return Err(ShadowRebaseError::InvalidDigest {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_id(field: &'static str, value: &str) -> Result<(), ShadowRebaseError> {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(ShadowRebaseError::InvalidIdentifier {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct NoopBackend;

    impl EffectBackend for NoopBackend {
        fn execute_effect(
            &mut self,
            _actor_id: &str,
            _request: &crate::guest_sdk::EffectRequest,
        ) -> Result<crate::guest_sdk::EffectResponse, String> {
            Ok(crate::guest_sdk::EffectResponse::Ack)
        }
    }

    const V1_WAT: &str = r#"
    (module
      (memory (export "memory") 1 2)
      (func (export "write_balance") (param $v i64) (result i64)
        (i64.store (i32.const 0) (local.get $v))
        (local.get $v)
      )
    )
    "#;

    const V2_WAT: &str = r#"
    (module
      (memory (export "memory") 1 2)
      (func (export "verify_rebased_balance") (param $bonus i64) (result i64)
        (local $cur i64)
        (local.set $cur (i64.load (i32.const 0)))
        (local.set $cur (i64.add (local.get $cur) (local.get $bonus)))
        (i64.store (i32.const 0) (local.get $cur))
        (local.get $cur)
      )
    )
    "#;

    #[test]
    // r[verify aspen.w9.shadow_live_upgrade]
    fn rebases_live_actor_snapshot_into_shadow_wasm_host_and_fails_closed_on_parity_or_digest_error()
    -> Result<(), Box<dyn std::error::Error>> {
        let v1_wasm = wat::parse_str(V1_WAT)?;
        let v2_wasm = wat::parse_str(V2_WAT)?;
        let v2_digest = blake3::hash(&v2_wasm).to_hex().to_string();
        let prolly_root = blake3::hash(b"prolly-root-v1").to_hex().to_string();
        let limits = crate::wasmtime_host::WasmtimeHostLimits {
            max_memory_pages: 2,
            turn_fuel_budget: 100_000,
            ..crate::wasmtime_host::WasmtimeHostLimits::default()
        };

        // Run active v1 actor and capture live snapshot.
        let mut active_host = crate::wasmtime_host::WasmtimeEffectHost::new(
            crate::wasmtime_host::ActorInstanceSpec {
                actor_id: "actor-live-1",
                host_arch: crate::wasmtime_host::PortableArch::X86_64Linux,
                wasm_bytes: &v1_wasm,
                allowed_capabilities: &[crate::guest_sdk::EffectCapability::KvRead],
                limits,
            },
            NoopBackend,
        )?;
        let (bal, _) = active_host.call_export_i64("write_balance", 150)?;
        assert_eq!(bal, 150);
        let live_snapshot = active_host.snapshot()?;
        let live_snapshot_before = live_snapshot.clone();

        // Rebase onto v2 candidate inside isolated shadow host.
        let receipt = execute_shadow_wasm_rebase(
            &ShadowWasmRebaseRequest {
                shadow_actor_id: "actor-shadow-1",
                target_arch: crate::wasmtime_host::PortableArch::X86_64Linux,
                source_snapshot: &live_snapshot,
                source_prolly_root_digest: &prolly_root,
                candidate_wasm_bytes: &v2_wasm,
                declared_candidate_module_digest: &v2_digest,
                allowed_capabilities: &[crate::guest_sdk::EffectCapability::KvRead],
                limits,
                probe_export: "verify_rebased_balance",
                probe_arg: 25,
                expected_probe_return: 175,
            },
            NoopBackend,
        )?;
        assert_eq!(receipt.probe_return_value, 175);
        assert_eq!(verify_shadow_wasm_rebase_receipt(&receipt), Ok(()));
        // Active live snapshot is completely unmutated.
        assert_eq!(live_snapshot, live_snapshot_before);

        // Probe parity mismatch fails closed.
        let parity_err = execute_shadow_wasm_rebase(
            &ShadowWasmRebaseRequest {
                shadow_actor_id: "actor-shadow-1",
                target_arch: crate::wasmtime_host::PortableArch::X86_64Linux,
                source_snapshot: &live_snapshot,
                source_prolly_root_digest: &prolly_root,
                candidate_wasm_bytes: &v2_wasm,
                declared_candidate_module_digest: &v2_digest,
                allowed_capabilities: &[crate::guest_sdk::EffectCapability::KvRead],
                limits,
                probe_export: "verify_rebased_balance",
                probe_arg: 25,
                expected_probe_return: 999,
            },
            NoopBackend,
        );
        assert_eq!(
            parity_err,
            Err(ShadowRebaseError::ParityMismatch {
                expected_return: 999,
                observed_return: 175,
            })
        );
        assert_eq!(live_snapshot, live_snapshot_before);

        // Wrong declared module digest fails closed.
        let bad_digest = blake3::hash(b"other-wasm").to_hex().to_string();
        let digest_err = execute_shadow_wasm_rebase(
            &ShadowWasmRebaseRequest {
                shadow_actor_id: "actor-shadow-1",
                target_arch: crate::wasmtime_host::PortableArch::X86_64Linux,
                source_snapshot: &live_snapshot,
                source_prolly_root_digest: &prolly_root,
                candidate_wasm_bytes: &v2_wasm,
                declared_candidate_module_digest: &bad_digest,
                allowed_capabilities: &[crate::guest_sdk::EffectCapability::KvRead],
                limits,
                probe_export: "verify_rebased_balance",
                probe_arg: 25,
                expected_probe_return: 175,
            },
            NoopBackend,
        );
        assert_eq!(
            digest_err,
            Err(ShadowRebaseError::CandidateModuleDigestMismatch {
                declared: bad_digest,
                actual: v2_digest,
            })
        );
        Ok(())
    }
}
