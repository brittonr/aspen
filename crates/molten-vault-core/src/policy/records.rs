//! Secret record, metadata, rotation notification, and revocation data structures.

/// Envelope-encrypted secret version stored in `SecretCatalog` and replicated state.
///
/// Zero plaintext is ever held in this struct. Its `Debug` implementation redacts raw cryptographic
/// buffers (`nonce`, `wrapped_dek`, `dek_nonce`, `ciphertext`).
#[derive(Clone)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvelopeCiphertext {
    pub version: u64,
    pub algorithm: alloc::string::String,
    pub nonce: alloc::vec::Vec<u8>,
    pub wrapped_dek: alloc::vec::Vec<u8>,
    pub dek_nonce: alloc::vec::Vec<u8>,
    pub ciphertext: alloc::vec::Vec<u8>,
    pub aad_blake3: alloc::string::String,
    pub ciphertext_blake3: alloc::string::String,
    pub created_ms: u64,
}

impl EnvelopeCiphertext {
    /// Validate structural invariants, algorithm tag, and BLAKE3 commitments against `id` without
    /// requiring the cluster KEK.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] or
    /// [`crate::identity::SecretError::Crypto`] if malformed or tampered.
    pub fn validate(&self, id: &crate::identity::SecretId) -> core::result::Result<(), crate::identity::SecretError> {
        id.validate()?;
        if self.version == 0 {
            return Err(crate::identity::SecretError::validation("envelope version must be >= 1"));
        }
        if self.algorithm != crate::crypto::ENVELOPE_ALGORITHM {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "unsupported envelope algorithm `{}`",
                self.algorithm
            )));
        }
        if (self.nonce.len() as u64) != crate::crypto::AEAD_NONCE_BYTES {
            return Err(crate::identity::SecretError::validation("envelope nonce must be 12 bytes"));
        }
        if (self.dek_nonce.len() as u64) != crate::crypto::AEAD_NONCE_BYTES {
            return Err(crate::identity::SecretError::validation("envelope dek_nonce must be 12 bytes"));
        }
        if (self.wrapped_dek.len() as u64) != crate::crypto::WRAPPED_DEK_BYTES {
            return Err(crate::identity::SecretError::validation("envelope wrapped_dek has invalid length"));
        }
        let ct_len = self.ciphertext.len() as u64;
        if ct_len < crate::crypto::AEAD_TAG_BYTES
            || ct_len > crate::policy::MAX_PLAINTEXT_BYTES.saturating_add(crate::crypto::AEAD_TAG_BYTES)
        {
            return Err(crate::identity::SecretError::validation("envelope ciphertext length is out of bounds"));
        }
        let expected_aad = crate::crypto::compute_aad_blake3(id, self.version, &self.dek_nonce);
        if !crate::identity::encoding::ct_eq_str([&self.aad_blake3, &expected_aad]) {
            return Err(crate::identity::SecretError::crypto(
                "envelope aad_blake3 does not match secret id, version, and dek_nonce",
            ));
        }
        let expected_ct = crate::crypto::compute_ciphertext_blake3(self);
        if !crate::identity::encoding::ct_eq_str([&self.ciphertext_blake3, &expected_ct]) {
            return Err(crate::identity::SecretError::crypto("envelope ciphertext_blake3 commitment mismatch"));
        }
        debug_assert!(self.version >= 1);
        debug_assert_eq!(self.algorithm, crate::crypto::ENVELOPE_ALGORITHM);
        Ok(())
    }
}

impl core::fmt::Debug for EnvelopeCiphertext {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EnvelopeCiphertext")
            .field("version", &self.version)
            .field("algorithm", &self.algorithm)
            .field("nonce", &"[REDACTED]")
            .field("wrapped_dek", &"[REDACTED]")
            .field("dek_nonce", &"[REDACTED]")
            .field("ciphertext", &"[REDACTED]")
            .field("ciphertext_len", &self.ciphertext.len())
            .field("aad_blake3", &self.aad_blake3)
            .field("ciphertext_blake3", &self.ciphertext_blake3)
            .field("created_ms", &self.created_ms)
            .finish()
    }
}

/// Stored secret record inside `SecretCatalog` (ciphertext + metadata + ACL only).
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretRecord {
    pub id: crate::identity::SecretId,
    pub envelope: EnvelopeCiphertext,
    pub acl: crate::policy::SecretAcl,
    pub created_ms: u64,
    pub updated_by: alloc::string::String,
    pub updated_ms: u64,
}

/// Public metadata summary returned by `list_metadata()` — never carries ciphertexts or plaintext.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretMetadata {
    pub id: crate::identity::SecretId,
    pub version: u64,
    pub algorithm: alloc::string::String,
    pub aad_blake3: alloc::string::String,
    pub ciphertext_blake3: alloc::string::String,
    pub acl: crate::policy::SecretAcl,
    pub created_ms: u64,
    pub updated_by: alloc::string::String,
    pub updated_ms: u64,
}

/// Notification payload emitted on every successful `put_or_rotate`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotationNotification {
    pub id: crate::identity::SecretId,
    pub version: u64,
    pub ciphertext_blake3: alloc::string::String,
    pub affected_machines: alloc::collections::BTreeSet<alloc::string::String>,
    pub affected_units: alloc::collections::BTreeSet<alloc::string::String>,
    pub updated_by: alloc::string::String,
    pub updated_ms: u64,
}

/// Persisted instant revocation record for a compromised or retired machine.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineRevocation {
    pub machine: alloc::string::String,
    pub actor: alloc::string::String,
    pub reason: alloc::string::String,
    pub revoked_ms: u64,
}
