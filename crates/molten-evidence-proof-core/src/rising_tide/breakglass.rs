//! Hardware-backed emergency override (`aspen.rising-tide.break-glass.v1`) for world promotion.
// pqc-interop-quarantine: Rising-Tide v1 Ed25519 receipt verification interop pending ML-DSA-87
// receipt v2 migration

/// Hardware-backed emergency override for world promotion (`aspen.rising-tide.break-glass.v1`).
///
/// Only admitted when signed with a valid Ed25519 signature, bound to the exact candidate
/// generation, carrying non-empty `non_claims`, unexpired, and declaring an allowed hardware
/// `approver_kind` (such as `iphone-secure-enclave-faceid` or `yubikey-piv`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HardwareBreakGlass {
    pub schema: alloc::string::String,
    pub candidate_generation_blake3: alloc::string::String,
    pub approver_kind: alloc::string::String,
    pub reason: alloc::string::String,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
    pub issued_at_unix_secs: u64,
    pub expires_at_unix_secs: u64,
    pub signer_key_id: alloc::string::String,
    pub signature_hex: alloc::string::String,
}

impl HardwareBreakGlass {
    /// Deterministic, domain-separated, length-prefixed signing payload for hardware break-glass.
    pub fn canonical_signing_payload(&self) -> alloc::vec::Vec<u8> {
        let mut buf = alloc::vec::Vec::with_capacity(256);
        buf.extend_from_slice(super::RISING_TIDE_BREAK_GLASS_SIGNING_DOMAIN);
        buf = super::crypto::push_len_prefixed_str(buf, &self.schema);
        buf = super::crypto::push_len_prefixed_str(buf, &self.candidate_generation_blake3);
        buf = super::crypto::push_len_prefixed_str(buf, &self.approver_kind);
        buf = super::crypto::push_len_prefixed_str(buf, &self.reason);
        buf = super::crypto::push_str_slice(buf, &self.non_claims);
        buf.extend_from_slice(&self.issued_at_unix_secs.to_le_bytes());
        buf.extend_from_slice(&self.expires_at_unix_secs.to_le_bytes());
        super::crypto::push_len_prefixed_str(buf, &self.signer_key_id)
    }

    pub fn validate_fields(&self) -> Result<(), super::RisingTideError> {
        if self.schema != super::RISING_TIDE_BREAK_GLASS_SCHEMA {
            return Err(super::RisingTideError::InvalidSchema {
                expected: super::RISING_TIDE_BREAK_GLASS_SCHEMA,
                actual: self.schema.clone(),
            });
        }
        super::crypto::validate_blake3_hex(
            &self.candidate_generation_blake3,
            molten_preserves_core::view::FieldLabel("candidate_generation_blake3"),
        )?;
        if !super::ALLOWED_BREAK_GLASS_APPROVER_KINDS.contains(&self.approver_kind.as_str()) {
            return Err(super::RisingTideError::InvalidBreakGlass(alloc::format!(
                "unsupported approver_kind `{}` (allowed: {})",
                self.approver_kind,
                super::ALLOWED_BREAK_GLASS_APPROVER_KINDS.join(", ")
            )));
        }
        super::crypto::require_non_empty(&self.reason, molten_preserves_core::view::FieldLabel("reason"))?;
        super::crypto::validate_non_claims(&self.non_claims)?;
        if self.expires_at_unix_secs < self.issued_at_unix_secs {
            return Err(super::RisingTideError::InvalidBreakGlass(alloc::string::String::from(
                "expires_at_unix_secs must be >= issued_at_unix_secs",
            )));
        }
        super::crypto::require_non_empty(
            &self.signer_key_id,
            molten_preserves_core::view::FieldLabel("signer_key_id"),
        )?;
        debug_assert_eq!(self.schema, super::RISING_TIDE_BREAK_GLASS_SCHEMA);
        debug_assert!(self.expires_at_unix_secs >= self.issued_at_unix_secs);
        Ok(())
    }

    pub fn sign_with_key(&mut self, signing_key: &ed25519_dalek::SigningKey) -> Result<(), super::RisingTideError> {
        self.signer_key_id = super::crypto::verifying_key_id(&signing_key.verifying_key());
        self.validate_fields()?;
        let payload = self.canonical_signing_payload();
        let signature = ed25519_dalek::Signer::sign(signing_key, &payload);
        self.signature_hex = super::crypto::encode_hex(&signature.to_bytes());
        Ok(())
    }

    pub fn verify(
        &self,
        expected_candidate_gen: &str,
        now_unix_secs: u64,
        trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
    ) -> Result<ed25519_dalek::VerifyingKey, super::RisingTideError> {
        if trusted_pubkeys.is_empty() {
            return Err(super::RisingTideError::EmptyTrustedKeyset);
        }
        self.validate_fields()?;
        if self.candidate_generation_blake3 != expected_candidate_gen {
            return Err(super::RisingTideError::InvalidBreakGlass(alloc::format!(
                "break-glass candidate_generation_blake3 `{}` does not match `{expected_candidate_gen}`",
                self.candidate_generation_blake3
            )));
        }
        if now_unix_secs < self.issued_at_unix_secs {
            return Err(super::RisingTideError::InvalidBreakGlass(alloc::format!(
                "break-glass token is not yet valid: issued_at={} > now={now_unix_secs}",
                self.issued_at_unix_secs
            )));
        }
        if now_unix_secs > self.expires_at_unix_secs {
            return Err(super::RisingTideError::InvalidBreakGlass(alloc::format!(
                "break-glass token expired at {} (now={now_unix_secs})",
                self.expires_at_unix_secs
            )));
        }
        let key = super::crypto::parse_verifying_key_id(&self.signer_key_id)?;
        if !super::crypto::is_key_trusted(&key, trusted_pubkeys) {
            return Err(super::RisingTideError::UntrustedSigner(self.signer_key_id.clone()));
        }
        super::crypto::verify_ed25519_strict(&key, &self.canonical_signing_payload(), &self.signature_hex)?;
        debug_assert_eq!(self.candidate_generation_blake3, expected_candidate_gen);
        debug_assert!(now_unix_secs <= self.expires_at_unix_secs);
        Ok(key)
    }
}
