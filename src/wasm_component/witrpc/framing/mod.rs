//! Canonical `b"MWR1"` stream frame models, pooled ALPN isolation key, and dual WIT-wire +
//! packed Preserves identity measurement for `molten-fabric-wit-rpc-v1`.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

mod wire;

pub use wire::decode_request_frame;
pub use wire::decode_response_frame;
pub use wire::encode_request_frame;
pub use wire::encode_response_frame;
pub use wire::read_framed_bytes;
pub use wire::write_framed_bytes;

/// Distinct QUIC pool key binding `(endpoint_id, alpn, generation)` so `molten/fabric-wit-rpc/1`
/// never shares a pooled connection entry with `molten/mesh-pool/2`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PooledAlpnKey {
    pub endpoint_id: String,
    pub alpn: String,
    pub generation: u64,
}

impl PooledAlpnKey {
    pub fn validate(&self) -> Result<(), molten_wasm_policy_core::witrpc::model::DenialReceipt> {
        if self.alpn != molten_wasm_policy_core::witrpc::ALPN {
            return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::CrossAlpnDispatchDenied,
                format!("pooled ALPN {} cannot dispatch {}", self.alpn, molten_wasm_policy_core::witrpc::ALPN),
            ));
        }
        if self.endpoint_id.trim().is_empty() {
            return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::InvalidEvidenceRef,
                "pooled ALPN key requires non-empty endpoint_id",
            ));
        }
        Ok(())
    }
}

/// Canonical wire request frame prefixed with `b"MWR1"` and carrying dual payload bytes.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireRequestFrame {
    pub profile_id: String,
    pub codec: molten_wasm_policy_core::witrpc::model::WireCodecKind,
    pub caller: molten_wasm_policy_core::witrpc::model::BundleBinding,
    pub callee: molten_wasm_policy_core::witrpc::model::BundleBinding,
    pub method_scope: molten_wasm_policy_core::witrpc::model::MethodScope,
    pub authority: molten_wasm_policy_core::witrpc::model::AuthorityBinding,
    pub resources: molten_wasm_policy_core::witrpc::model::ResourceBinding,
    pub delivery: molten_wasm_policy_core::witrpc::model::DeliveryBinding,
    pub retry_dedup: molten_wasm_policy_core::witrpc::model::RetryDedupContext,
    pub request_identity: molten_wasm_policy_core::witrpc::model::DualPayloadIdentity,
    pub replay_context_ref: String,
    pub wit_wire_bytes: Vec<u8>,
    pub preserves_bytes: Vec<u8>,
}

/// Canonical wire response frame carrying either admitted response payloads + transcript or a
/// canonical denial receipt.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[octet::sealed_enum]
pub enum WireResponseFrame {
    Admitted {
        response_identity: molten_wasm_policy_core::witrpc::model::DualPayloadIdentity,
        wit_wire_bytes: Vec<u8>,
        preserves_bytes: Vec<u8>,
        transcript: Box<molten_wasm_policy_core::witrpc::model::TranscriptRecord>,
        transcript_ref: String,
    },
    Denied {
        schema_id: String,
        class: molten_wasm_policy_core::witrpc::model::DenialClass,
        detail: String,
        receipt_ref: String,
    },
}

/// Computes and verifies dual WIT-wire digest + canonical packed Preserves identity over raw bytes.
pub fn measure_dual_identity(
    wit_wire_bytes: &[u8],
    preserves_bytes: &[u8],
    max_payload_bytes: u64,
) -> Result<
    molten_wasm_policy_core::witrpc::model::DualPayloadIdentity,
    molten_wasm_policy_core::witrpc::model::DenialReceipt,
> {
    let preserves_ref =
        molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(preserves_bytes, max_payload_bytes)
            .map_err(|denial| {
                molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                    molten_wasm_policy_core::witrpc::model::DenialClass::ResourceLimitDenied,
                    format!("canonical Preserves payload rejected: {denial}"),
                )
            })?;
    let wit_len_bytes = u64::try_from(wit_wire_bytes.len()).map_err(|_| {
        molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::ResourceLimitDenied,
            "WIT wire payload length overflow",
        )
    })?;
    let preserves_len_bytes = u64::try_from(preserves_bytes.len()).map_err(|_| {
        molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::ResourceLimitDenied,
            "Preserves payload length overflow",
        )
    })?;
    if wit_len_bytes > max_payload_bytes || preserves_len_bytes > max_payload_bytes {
        return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::ResourceLimitDenied,
            "dual payload exceeds admitted byte ceiling",
        ));
    }
    let wit_wire_digest_ref = molten_preserves_core::identity::ContentRef::of_bytes(wit_wire_bytes).into_string();
    debug_assert!(wit_len_bytes <= max_payload_bytes);
    debug_assert!(preserves_len_bytes <= max_payload_bytes);
    Ok(molten_wasm_policy_core::witrpc::model::DualPayloadIdentity {
        wit_wire_digest_ref,
        preserves_ref,
        payload_bytes: preserves_len_bytes,
    })
}
