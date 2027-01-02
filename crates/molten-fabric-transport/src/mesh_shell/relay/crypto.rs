//! Per-recipient-scope authenticated encryption and Ed25519 signing for `SignedAddressHint`
//! envelopes under `molten-iroh-mesh-relay-v1`.

// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;

const SCOPE_KEY_ID_DOMAIN: &str = "molten.mesh_relay.scope_key_id.v1";
const HINT_ENC_KEY_DOMAIN: &str = "molten.mesh_relay.hint_enc.v1";
const HINT_MAC_KEY_DOMAIN: &str = "molten.mesh_relay.hint_mac.v1";
const AUTH_TAG_BYTES: usize = 32;

/// Per-recipient-scope 256-bit symmetric key material (redacted in `Debug`).
#[derive(Clone, PartialEq, Eq)]
pub struct ScopeSecretKey {
    bytes: [u8; 32],
    key_id: ScopeKeyId,
}

impl std::fmt::Debug for ScopeSecretKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ScopeSecretKey")
            .field("key_id", &self.key_id)
            .field("bytes", &"redacted")
            .finish()
    }
}

impl ScopeSecretKey {
    /// Constructs a scope secret key and derives its canonical `blake3:` [`ScopeKeyId`].
    pub fn from_bytes(bytes: [u8; 32]) -> Result<Self, FrameError> {
        let derived = blake3::derive_key(SCOPE_KEY_ID_DOMAIN, &bytes);
        let reference = format!("blake3:{}", blake3::Hash::from_bytes(derived).to_hex());
        let key_id = ScopeKeyId::new(&reference).map_err(FrameError::Relay)?;
        Ok(Self { bytes, key_id })
    }

    pub const fn key_id(&self) -> &ScopeKeyId {
        &self.key_id
    }
}

/// Encrypted envelope plus authenticated ciphertext bytes ready for hint transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedAddressHint {
    pub envelope: EncryptedHintEnvelope,
    pub ciphertext: Vec<u8>,
}

/// Signs `hint` with `signer_secret` (Ed25519) and encrypts it exclusively to `scope_key` with
/// AAD bound to `(profile_id, cluster_id, allowed_recipient_scope, scope_key_id,
/// membership_epoch)`.
pub fn seal_signed_hint(
    signer_secret: &iroh::SecretKey,
    scope_key: &ScopeSecretKey,
    hint: &SignedAddressHint,
    nonce: [u8; HINT_NONCE_BYTES],
) -> Result<SealedAddressHint, FrameError> {
    if nonce.iter().all(|byte| *byte == 0) {
        return Err(FrameError::Relay(MeshRelayIssue::InvalidEnvelopeNonce));
    }
    let expected_signer = format!("iroh:{}", signer_secret.public());
    if hint.signer_endpoint_id.as_str() != expected_signer {
        return Err(FrameError::Relay(MeshRelayIssue::InvalidSignature));
    }
    let signing_digest = hint_signing_digest(hint);
    let signature = signer_secret.sign(signing_digest.as_bytes());
    let plaintext = codec::encode_signed_hint_plaintext(hint, &signature)?;

    let mut envelope = EncryptedHintEnvelope {
        profile_id: hint.profile_id.clone(),
        cluster_id: hint.cluster_id.clone(),
        allowed_recipient_scope: hint.allowed_recipient_scope.clone(),
        scope_key_id: scope_key.key_id().clone(),
        membership_epoch: hint.membership_epoch,
        nonce,
        ciphertext_blake3: AckDigest::from_bytes([0u8; 32]),
        ciphertext_len_bytes: 0,
        aad_digest: AckDigest::from_bytes([0u8; 32]),
    };
    let aad_digest = envelope_aad_digest(&envelope);
    envelope.aad_digest = aad_digest;

    let enc_key = derive_subkey(HINT_ENC_KEY_DOMAIN, &scope_key.bytes, &nonce, aad_digest.as_bytes());
    let mac_key = derive_subkey(HINT_MAC_KEY_DOMAIN, &scope_key.bytes, &nonce, aad_digest.as_bytes());
    let ct_body = xor_keystream(&enc_key, &nonce, &plaintext);
    let tag = compute_auth_tag(&mac_key, aad_digest.as_bytes(), &nonce, &ct_body);

    let mut ciphertext = Vec::with_capacity(ct_body.len().saturating_add(AUTH_TAG_BYTES));
    ciphertext.extend_from_slice(&ct_body);
    ciphertext.extend_from_slice(tag.as_bytes());

    let ct_len_u32 =
        u32::try_from(ciphertext.len()).map_err(|_| FrameError::Relay(MeshRelayIssue::InvalidCiphertextBounds))?;
    if ct_len_u32 == 0 || ct_len_u32 > MAX_ENCRYPTED_HINT_CIPHERTEXT_BYTES {
        return Err(FrameError::Relay(MeshRelayIssue::InvalidCiphertextBounds));
    }
    envelope.ciphertext_len_bytes = ct_len_u32;
    envelope.ciphertext_blake3 = AckDigest::from_payload(&ciphertext);
    debug_assert!(ciphertext.len() >= AUTH_TAG_BYTES);
    debug_assert_eq!(envelope.scope_key_id, *scope_key.key_id());
    Ok(SealedAddressHint { envelope, ciphertext })
}

/// Authenticates and decrypts `sealed` with `scope_key`, then verifies the embedded Ed25519
/// signature over `hint_signing_digest`. Fails closed with [`FrameError::DecryptionFailed`] if
/// the key, AAD, nonce, or ciphertext tag does not match, leaking zero plaintext.
pub fn open_signed_hint(
    scope_key: &ScopeSecretKey,
    sealed: &SealedAddressHint,
) -> Result<(SignedAddressHint, HintSignatureStatus), FrameError> {
    let ct_len = u32::try_from(sealed.ciphertext.len()).map_err(|_| FrameError::DecryptionFailed)?;
    if ct_len != sealed.envelope.ciphertext_len_bytes
        || sealed.ciphertext.len() < AUTH_TAG_BYTES
        || AckDigest::from_payload(&sealed.ciphertext) != sealed.envelope.ciphertext_blake3
    {
        return Err(FrameError::DecryptionFailed);
    }
    let expected_aad = envelope_aad_digest(&sealed.envelope);
    if expected_aad != sealed.envelope.aad_digest {
        return Err(FrameError::DecryptionFailed);
    }
    let body_len = sealed.ciphertext.len().checked_sub(AUTH_TAG_BYTES).ok_or(FrameError::DecryptionFailed)?;
    let ct_body = sealed.ciphertext.get(..body_len).ok_or(FrameError::DecryptionFailed)?;
    let observed_tag_slice = sealed.ciphertext.get(body_len..).ok_or(FrameError::DecryptionFailed)?;
    let observed_tag_bytes: [u8; AUTH_TAG_BYTES] =
        observed_tag_slice.try_into().map_err(|_| FrameError::DecryptionFailed)?;

    let mac_key = derive_subkey(HINT_MAC_KEY_DOMAIN, &scope_key.bytes, &sealed.envelope.nonce, expected_aad.as_bytes());
    let expected_tag = compute_auth_tag(&mac_key, expected_aad.as_bytes(), &sealed.envelope.nonce, ct_body);
    if expected_tag != blake3::Hash::from_bytes(observed_tag_bytes) {
        return Err(FrameError::DecryptionFailed);
    }

    let enc_key = derive_subkey(HINT_ENC_KEY_DOMAIN, &scope_key.bytes, &sealed.envelope.nonce, expected_aad.as_bytes());
    let plaintext = xor_keystream(&enc_key, &sealed.envelope.nonce, ct_body);
    let (hint, signature) = codec::decode_signed_hint_plaintext(&plaintext)?;
    let sig_status = verify_ed25519_hint_signature(&hint, &signature);
    debug_assert_eq!(expected_aad, sealed.envelope.aad_digest);
    debug_assert_eq!(ct_len, sealed.envelope.ciphertext_len_bytes);
    Ok((hint, sig_status))
}

fn xor_keystream(enc_key: &[u8; 32], nonce: &[u8; HINT_NONCE_BYTES], input: &[u8]) -> Vec<u8> {
    let mut output = vec![0u8; input.len()];
    blake3::Hasher::new_keyed(enc_key).update(nonce).finalize_xof().fill(&mut output);
    for (dst, src) in output.iter_mut().zip(input.iter()) {
        *dst ^= *src;
    }
    output
}

fn verify_ed25519_hint_signature(hint: &SignedAddressHint, signature: &iroh::Signature) -> HintSignatureStatus {
    let Some(raw_id) = hint.signer_endpoint_id.as_str().strip_prefix("iroh:") else {
        return HintSignatureStatus::MissingOrInvalid;
    };
    let Ok(public_key) = raw_id.parse::<iroh::PublicKey>() else {
        return HintSignatureStatus::MissingOrInvalid;
    };
    let digest = hint_signing_digest(hint);
    match public_key.verify(digest.as_bytes(), signature) {
        Ok(()) => HintSignatureStatus::Verified {
            signer_endpoint_id: hint.signer_endpoint_id.clone(),
            signed_digest: digest,
        },
        Err(_) => HintSignatureStatus::MissingOrInvalid,
    }
}

fn derive_subkey(domain: &str, key: &[u8; 32], nonce: &[u8; HINT_NONCE_BYTES], aad: &[u8; 32]) -> [u8; 32] {
    let mut input = [0u8; 88];
    input[0..32].copy_from_slice(key);
    input[32..56].copy_from_slice(nonce);
    input[56..88].copy_from_slice(aad);
    blake3::derive_key(domain, &input)
}

fn compute_auth_tag(
    mac_key: &[u8; 32],
    aad: &[u8; 32],
    nonce: &[u8; HINT_NONCE_BYTES],
    ct_body: &[u8],
) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new_keyed(mac_key);
    hasher.update(aad);
    hasher.update(nonce);
    hasher.update(ct_body);
    hasher.finalize()
}
