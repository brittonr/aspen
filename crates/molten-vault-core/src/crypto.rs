//! AES-256-GCM envelope encryption with per-version DEKs, canonical AAD binding
//! `(secret_id, version, dek_nonce)`, BLAKE3 integrity commitments, and automatic zeroization of
//! DEKs. Pure and deterministic: entropy is passed explicitly by the imperative shell.

use aes_gcm::aead::Aead;
use aes_gcm::aead::KeyInit;

/// Byte length of the cluster KEK (256-bit AES key).
pub const CLUSTER_KEK_BYTES: u64 = 32;
pub(crate) const CLUSTER_KEK_BYTES_USIZE: usize = 32;
/// Byte length of each per-version Data Encryption Key (256-bit AES key).
pub const DEK_BYTES: u64 = 32;
const DEK_BYTES_USIZE: usize = 32;
/// Byte length of each AES-256-GCM nonce (96-bit).
pub const AEAD_NONCE_BYTES: u64 = 12;
const AEAD_NONCE_BYTES_USIZE: usize = 12;
/// Byte length of the AES-256-GCM authentication tag (128-bit).
pub const AEAD_TAG_BYTES: u64 = 16;
/// Byte length of a wrapped 32-byte DEK (32-byte plaintext + 16-byte GCM tag).
pub const WRAPPED_DEK_BYTES: u64 = DEK_BYTES + AEAD_TAG_BYTES;
/// Canonical algorithm label stored in [`crate::policy::EnvelopeCiphertext::algorithm`].
pub const ENVELOPE_ALGORITHM: &str = "aes-256-gcm/aes-256-gcm-kw";

const PAYLOAD_AAD_DOMAIN: &[u8] = b"aspen.vault.payload.v1\0";
const WRAP_AAD_DOMAIN: &[u8] = b"aspen.vault.dek-wrap.v1\0";
const CIPHERTEXT_DIGEST_DOMAIN: &[u8] = b"aspen.vault.ciphertext-commitment.v1\0";

/// Explicit entropy bundle supplied by the imperative shell (or deterministic test) for sealing
/// one secret envelope version.
#[derive(zeroize::Zeroize)]
#[derive(zeroize::ZeroizeOnDrop)]
pub struct EnvelopeEntropy {
    pub dek: [u8; DEK_BYTES_USIZE],
    pub nonce: [u8; AEAD_NONCE_BYTES_USIZE],
    pub dek_nonce: [u8; AEAD_NONCE_BYTES_USIZE],
}

impl core::fmt::Debug for EnvelopeEntropy {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("EnvelopeEntropy([REDACTED])")
    }
}

/// Parameters for [`seal_secret`].
pub struct SealRequest<'a> {
    pub kek: &'a crate::policy::ClusterKek,
    pub id: &'a crate::identity::SecretId,
    pub version: u64,
    pub plaintext: &'a [u8],
    pub now_ms: u64,
    pub entropy: EnvelopeEntropy,
}

#[derive(zeroize::Zeroize)]
#[derive(zeroize::ZeroizeOnDrop)]
struct ZeroizingDek([u8; DEK_BYTES_USIZE]);

/// Construct canonical payload AAD bound to `(secret_id, version, dek_nonce)`.
#[must_use]
pub fn canonical_payload_aad(id: &crate::identity::SecretId, version: u64, dek_nonce: &[u8]) -> alloc::vec::Vec<u8> {
    let canonical = id.canonical_string();
    let mut aad = alloc::vec::Vec::with_capacity(
        PAYLOAD_AAD_DOMAIN
            .len()
            .saturating_add(canonical.len())
            .saturating_add(13)
            .saturating_add(dek_nonce.len()),
    );
    aad.extend_from_slice(PAYLOAD_AAD_DOMAIN);
    aad.extend_from_slice(canonical.as_bytes());
    aad.extend_from_slice(b"\0v");
    aad.extend_from_slice(&version.to_be_bytes());
    aad.extend_from_slice(b"\0dn");
    aad.extend_from_slice(dek_nonce);
    aad
}

/// Construct canonical DEK key-wrap AAD bound to `(secret_id, version)`.
#[must_use]
pub fn canonical_wrap_aad(id: &crate::identity::SecretId, version: u64) -> alloc::vec::Vec<u8> {
    let canonical = id.canonical_string();
    let mut aad =
        alloc::vec::Vec::with_capacity(WRAP_AAD_DOMAIN.len().saturating_add(canonical.len()).saturating_add(10));
    aad.extend_from_slice(WRAP_AAD_DOMAIN);
    aad.extend_from_slice(canonical.as_bytes());
    aad.extend_from_slice(b"\0v");
    aad.extend_from_slice(&version.to_be_bytes());
    aad
}

pub(crate) fn compute_aad_blake3(
    id: &crate::identity::SecretId,
    version: u64,
    dek_nonce: &[u8],
) -> alloc::string::String {
    let aad = canonical_payload_aad(id, version, dek_nonce);
    alloc::string::String::from(blake3::hash(&aad).to_hex().as_str())
}

pub(crate) fn compute_ciphertext_blake3(envelope: &crate::policy::EnvelopeCiphertext) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(CIPHERTEXT_DIGEST_DOMAIN);
    hasher.update(&envelope.version.to_be_bytes());
    update_len_prefixed(&mut hasher, envelope.algorithm.as_bytes());
    update_len_prefixed(&mut hasher, envelope.aad_blake3.as_bytes());
    update_len_prefixed(&mut hasher, &envelope.dek_nonce);
    update_len_prefixed(&mut hasher, &envelope.wrapped_dek);
    update_len_prefixed(&mut hasher, &envelope.nonce);
    update_len_prefixed(&mut hasher, &envelope.ciphertext);
    alloc::string::String::from(hasher.finalize().to_hex().as_str())
}

fn update_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    let len = bytes.len() as u64;
    hasher.update(&len.to_be_bytes());
    hasher.update(bytes);
}

/// Seal `request.plaintext` into an [`crate::policy::EnvelopeCiphertext`] bound to
/// `(id, version, dek_nonce)` using caller-supplied [`EnvelopeEntropy`].
///
/// # Errors
/// Returns [`crate::identity::SecretError::Validation`] or
/// [`crate::identity::SecretError::Crypto`] on invalid inputs or encryption failure.
pub fn seal_secret(
    request: SealRequest<'_>,
) -> core::result::Result<crate::policy::EnvelopeCiphertext, crate::identity::SecretError> {
    request.id.validate()?;
    if request.version == 0 {
        return Err(crate::identity::SecretError::validation("secret version must be >= 1"));
    }
    if (request.plaintext.len() as u64) > crate::policy::MAX_PLAINTEXT_BYTES {
        return Err(crate::identity::SecretError::validation("secret plaintext exceeds 1 MiB maximum size"));
    }

    let payload_aad = canonical_payload_aad(request.id, request.version, &request.entropy.dek_nonce);
    let wrap_aad = canonical_wrap_aad(request.id, request.version);
    let aad_blake3 = alloc::string::String::from(blake3::hash(&payload_aad).to_hex().as_str());

    let dek_cipher = aes_gcm::Aes256Gcm::new(aes_gcm::Key::<aes_gcm::Aes256Gcm>::from_slice(&request.entropy.dek));
    let payload_nonce = aes_gcm::Nonce::from_slice(&request.entropy.nonce);
    let ciphertext = dek_cipher
        .encrypt(payload_nonce, aes_gcm::aead::Payload {
            msg: request.plaintext,
            aad: &payload_aad,
        })
        .map_err(|_| crate::identity::SecretError::crypto("failed to encrypt secret payload"))?;

    let kek_cipher = aes_gcm::Aes256Gcm::new(aes_gcm::Key::<aes_gcm::Aes256Gcm>::from_slice(request.kek.as_bytes()));
    let wrap_nonce = aes_gcm::Nonce::from_slice(&request.entropy.dek_nonce);
    let wrapped_dek = kek_cipher
        .encrypt(wrap_nonce, aes_gcm::aead::Payload {
            msg: &request.entropy.dek,
            aad: &wrap_aad,
        })
        .map_err(|_| crate::identity::SecretError::crypto("failed to wrap secret DEK"))?;

    let mut envelope = crate::policy::EnvelopeCiphertext {
        version: request.version,
        algorithm: alloc::string::String::from(ENVELOPE_ALGORITHM),
        nonce: request.entropy.nonce.to_vec(),
        wrapped_dek,
        dek_nonce: request.entropy.dek_nonce.to_vec(),
        ciphertext,
        aad_blake3,
        ciphertext_blake3: alloc::string::String::new(),
        created_ms: request.now_ms,
    };
    envelope.ciphertext_blake3 = compute_ciphertext_blake3(&envelope);
    drop(request.entropy);
    debug_assert!(envelope.version >= 1);
    debug_assert!(!envelope.ciphertext_blake3.is_empty());
    Ok(envelope)
}

/// Verify commitments, unwrap the DEK with `kek`, and AEAD-decrypt `envelope` bound to
/// `(id, envelope.version, envelope.dek_nonce)`.
///
/// # Errors
/// Returns [`crate::identity::SecretError::Crypto`] if commitments fail, KEK is wrong,
/// AAD/version/id mismatches, or ciphertext/wrapped_dek was tampered with.
pub fn open_secret(
    kek: &crate::policy::ClusterKek,
    id: &crate::identity::SecretId,
    envelope: &crate::policy::EnvelopeCiphertext,
) -> core::result::Result<crate::policy::SecretPlaintext, crate::identity::SecretError> {
    envelope.validate(id)?;

    let payload_aad = canonical_payload_aad(id, envelope.version, &envelope.dek_nonce);
    let wrap_aad = canonical_wrap_aad(id, envelope.version);

    let expected_aad_blake3 = alloc::string::String::from(blake3::hash(&payload_aad).to_hex().as_str());
    if !crate::identity::encoding::ct_eq_str([&envelope.aad_blake3, &expected_aad_blake3]) {
        return Err(crate::identity::SecretError::crypto("envelope AAD digest mismatch"));
    }

    let kek_cipher = aes_gcm::Aes256Gcm::new(aes_gcm::Key::<aes_gcm::Aes256Gcm>::from_slice(kek.as_bytes()));
    let wrap_nonce = aes_gcm::Nonce::from_slice(&envelope.dek_nonce);
    let mut raw_dek = kek_cipher
        .decrypt(wrap_nonce, aes_gcm::aead::Payload {
            msg: &envelope.wrapped_dek,
            aad: &wrap_aad,
        })
        .map_err(|_| crate::identity::SecretError::crypto("failed to unwrap secret DEK (authentication failed)"))?;

    if raw_dek.len() != DEK_BYTES_USIZE {
        zeroize::Zeroize::zeroize(&mut raw_dek);
        return Err(crate::identity::SecretError::crypto("unwrapped DEK has invalid length"));
    }
    let mut dek_arr = [0_u8; DEK_BYTES_USIZE];
    dek_arr.copy_from_slice(&raw_dek);
    zeroize::Zeroize::zeroize(&mut raw_dek);
    let dek = ZeroizingDek(dek_arr);

    let dek_cipher = aes_gcm::Aes256Gcm::new(aes_gcm::Key::<aes_gcm::Aes256Gcm>::from_slice(&dek.0));
    let payload_nonce = aes_gcm::Nonce::from_slice(&envelope.nonce);
    let plaintext = dek_cipher
        .decrypt(payload_nonce, aes_gcm::aead::Payload {
            msg: &envelope.ciphertext,
            aad: &payload_aad,
        })
        .map_err(|_| {
            crate::identity::SecretError::crypto("failed to decrypt secret payload (tampered or wrong AAD)")
        })?;

    drop(dek);
    debug_assert_eq!(dek_arr.len(), DEK_BYTES_USIZE);
    debug_assert!(crate::identity::encoding::ct_eq_str([&envelope.aad_blake3, &expected_aad_blake3]));
    Ok(crate::policy::SecretPlaintext::new(plaintext))
}
