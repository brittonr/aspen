//! Domain-separated BLAKE3 transcript hashing and hybrid PQ session key derivation.

use super::*;

/// Compute a canonical `blake3:<hex>` digest reference for `.npkg v3` bundle or proof bytes.
#[must_use]
pub fn compute_npkg_v3_blake3_ref(bytes: &[u8]) -> alloc::string::String {
    alloc::format!("blake3:{}", blake3::hash(bytes).to_hex())
}

/// Compute the canonical `blake3:<hex>` handshake transcript reference bound by both peers.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn compute_hybrid_pq_transcript_ref(
    input: &HybridPqTranscriptInput<'_>,
) -> Result<alloc::string::String, HybridPqIssue> {
    validate_hybrid_pq_suite_id(input.suite_id)?;
    if input.protocol_alpn != HYBRID_PQ_REQUIRED_ALPN {
        return Err(HybridPqIssue::InvalidProtocolAlpn);
    }
    if input.protocol_version < 2 {
        return Err(HybridPqIssue::InvalidProtocolVersion);
    }
    if !is_valid_endpoint_id(input.initiator_endpoint_id)
        || !is_valid_endpoint_id(input.responder_endpoint_id)
        || input.initiator_endpoint_id == input.responder_endpoint_id
    {
        return Err(HybridPqIssue::InvalidEndpointIdentity);
    }
    if (input.initiator_x25519_public_key.len() as u64) != X25519_KEY_SHARE_BYTES
        || (input.responder_x25519_public_key.len() as u64) != X25519_KEY_SHARE_BYTES
    {
        return Err(HybridPqIssue::MalformedX25519KeyShare);
    }
    if (input.ml_kem_1024_ciphertext.len() as u64) != ML_KEM_1024_CIPHERTEXT_BYTES {
        return Err(HybridPqIssue::MalformedMlKem1024Ciphertext);
    }
    if !crate::shared::is_canonical_blake3_ref(input.bundle_proof_ref) {
        return Err(HybridPqIssue::BundleProofMismatch);
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update(HYBRID_PQ_TRANSCRIPT_DOMAIN);
    hash_len_prefixed(&mut hasher, input.suite_id.as_bytes());
    hash_len_prefixed(&mut hasher, input.protocol_alpn.as_bytes());
    hasher.update(&input.protocol_version.to_le_bytes());
    hash_len_prefixed(&mut hasher, input.initiator_endpoint_id.as_bytes());
    hash_len_prefixed(&mut hasher, input.responder_endpoint_id.as_bytes());
    hash_len_prefixed(&mut hasher, input.initiator_x25519_public_key);
    hash_len_prefixed(&mut hasher, input.responder_x25519_public_key);
    hash_len_prefixed(&mut hasher, input.ml_kem_1024_ciphertext);
    hash_len_prefixed(&mut hasher, input.bundle_proof_ref.as_bytes());
    let digest = alloc::format!("blake3:{}", hasher.finalize().to_hex());
    debug_assert!(crate::shared::is_canonical_blake3_ref(&digest));
    debug_assert_ne!(digest, input.bundle_proof_ref);
    Ok(digest)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum HandshakeRole {
    Responder,
    Initiator,
}

/// Derive directional `(tx_key, rx_key)` traffic keys from the master hybrid session key.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
#[must_use]
pub fn derive_directional_hybrid_pq_keys(master_key: &[u8; 32], role: HandshakeRole) -> ([u8; 32], [u8; 32]) {
    let i2r = blake3::derive_key(HYBRID_PQ_INITIATOR_TX_CONTEXT, master_key);
    let r2i = blake3::derive_key(HYBRID_PQ_RESPONDER_TX_CONTEXT, master_key);
    match role {
        HandshakeRole::Initiator => (i2r, r2i),
        HandshakeRole::Responder => (r2i, i2r),
    }
}

/// Derive a 32-byte hybrid session key from externally computed `X25519` and `ML-KEM-1024`
/// shared secrets using domain-separated BLAKE3 KDF (`aspen-mesh-hybrid-pq-v1`).
///
/// Fails closed if either shared secret is all-zero, endpoints are invalid, or transcript /
/// `.npkg v3` bundle proof references are not canonical `blake3:` digests.
// r[impl molten.fabric_transport.hybrid_pq_mesh_key_exchange]
pub fn derive_hybrid_pq_session_key(input: &HybridPqSessionKeyInput<'_>) -> Result<[u8; 32], HybridPqIssue> {
    if is_all_zero_32(input.x25519_shared_secret) || is_all_zero_32(input.ml_kem_1024_shared_secret) {
        return Err(HybridPqIssue::ZeroSharedSecret);
    }
    if input.protocol_alpn != HYBRID_PQ_REQUIRED_ALPN {
        return Err(HybridPqIssue::InvalidProtocolAlpn);
    }
    if input.protocol_version < 2 {
        return Err(HybridPqIssue::InvalidProtocolVersion);
    }
    if !is_valid_endpoint_id(input.local_endpoint_id)
        || !is_valid_endpoint_id(input.remote_endpoint_id)
        || input.local_endpoint_id == input.remote_endpoint_id
    {
        return Err(HybridPqIssue::InvalidEndpointIdentity);
    }
    if !crate::shared::is_canonical_blake3_ref(input.transcript_ref) {
        return Err(HybridPqIssue::TranscriptMismatch);
    }
    if !crate::shared::is_canonical_blake3_ref(input.bundle_proof_ref) {
        return Err(HybridPqIssue::BundleProofMismatch);
    }

    let mut ikm_hasher = blake3::Hasher::new();
    ikm_hasher.update(HYBRID_PQ_KDF_MATERIAL_DOMAIN);
    ikm_hasher.update(input.x25519_shared_secret);
    ikm_hasher.update(input.ml_kem_1024_shared_secret);
    hash_len_prefixed(&mut ikm_hasher, HYBRID_PQ_SUITE_ID.as_bytes());
    hash_len_prefixed(&mut ikm_hasher, input.protocol_alpn.as_bytes());
    ikm_hasher.update(&input.protocol_version.to_le_bytes());
    hash_len_prefixed(&mut ikm_hasher, input.local_endpoint_id.as_bytes());
    hash_len_prefixed(&mut ikm_hasher, input.remote_endpoint_id.as_bytes());
    hash_len_prefixed(&mut ikm_hasher, input.transcript_ref.as_bytes());
    hash_len_prefixed(&mut ikm_hasher, input.bundle_proof_ref.as_bytes());
    let ikm = ikm_hasher.finalize();
    let key = blake3::derive_key(HYBRID_PQ_KDF_DOMAIN, ikm.as_bytes());
    debug_assert!(!is_all_zero_32(input.x25519_shared_secret) && !is_all_zero_32(input.ml_kem_1024_shared_secret));
    debug_assert_ne!(key, *input.x25519_shared_secret);
    Ok(key)
}

pub(super) fn is_valid_endpoint_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= crate::fabric_transport::MAX_TRANSPORT_TEXT_BYTES
        && value.bytes().all(|byte| byte.is_ascii_graphic())
}

fn is_all_zero_32(bytes: &[u8; 32]) -> bool {
    let mut acc = 0_u8;
    for &b in bytes {
        acc |= b;
    }
    acc == 0
}

pub(super) fn hash_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}
