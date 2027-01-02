//! Bound signer suites, envelope types, key commitment digests, and pure sealing helpers.

use super::proof::*;
use super::*;

/// Cryptographic signer suite bound to the hardware-rooted Aspen Vault KEK.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "suite", rename_all = "snake_case")]
#[octet::sealed_enum]
pub enum SignerSuite {
    /// Mantle VCS Ed25519 builder/quorum signing key.
    MantleEd25519Quorum { quorum_threshold: u8, quorum_total: u8 },
    /// Noble post-quantum stateful hash-based LMS/HSS signing key.
    NobleLmsHss { tree_height: u8, winternitz_w: u8 },
    /// Lattice UCAN capability delegation signing key.
    LatticeUcan {
        audience_did: alloc::string::String,
        capability_scope: alloc::string::String,
    },
}

impl SignerSuite {
    /// Stable machine-readable suite label.
    #[must_use]
    pub const fn kind_label(&self) -> &'static str {
        match self {
            Self::MantleEd25519Quorum { .. } => "mantle_ed25519_quorum",
            Self::NobleLmsHss { .. } => "noble_lms_hss",
            Self::LatticeUcan { .. } => "lattice_ucan",
        }
    }

    /// Validate suite parameters fail-closed.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on invalid quorum, LMS/HSS, or UCAN
    /// metadata bounds.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        match self {
            Self::MantleEd25519Quorum {
                quorum_threshold,
                quorum_total,
            } => {
                if *quorum_threshold == 0 || *quorum_total < *quorum_threshold {
                    return Err(crate::identity::SecretError::validation(
                        "mantle_ed25519_quorum requires 1 <= quorum_threshold <= quorum_total",
                    ));
                }
                Ok(())
            }
            Self::NobleLmsHss {
                tree_height,
                winternitz_w,
            } => {
                if *tree_height == 0 || *tree_height > 25 {
                    return Err(crate::identity::SecretError::validation(
                        "noble_lms_hss tree_height must be in 1..=25",
                    ));
                }
                if !matches!(*winternitz_w, 1 | 2 | 4 | 8) {
                    return Err(crate::identity::SecretError::validation(
                        "noble_lms_hss winternitz_w must be one of 1, 2, 4, or 8",
                    ));
                }
                Ok(())
            }
            Self::LatticeUcan {
                audience_did,
                capability_scope,
            } => {
                validate_meta_field(crate::identity::FieldName("lattice_ucan.audience_did"), audience_did)?;
                validate_meta_field(crate::identity::FieldName("lattice_ucan.capability_scope"), capability_scope)?;
                Ok(())
            }
        }
    }
}

/// Envelope-encrypted signer key bound to the Aspen Vault Cluster KEK.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundSignerEnvelope {
    pub signer_id: alloc::string::String,
    pub suite: SignerSuite,
    pub secret_id: crate::identity::SecretId,
    pub version: u64,
    pub sealed_key_material: crate::policy::EnvelopeCiphertext,
    pub key_commitment_hex: alloc::string::String,
}

impl BoundSignerEnvelope {
    /// Validate structural invariants of this bound signer envelope.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if any field is malformed.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        crate::identity::validate_slug(crate::identity::FieldName("bound_signer.signer_id"), &self.signer_id)?;
        self.suite.validate()?;
        self.secret_id.validate()?;
        if self.version == 0 {
            return Err(crate::identity::SecretError::validation("bound signer version must be >= 1"));
        }
        let _decoded = crate::identity::encoding::decode_lower_hex_32(
            &self.key_commitment_hex,
            crate::identity::FieldName("bound signer key commitment"),
        )?;
        Ok(())
    }
}

/// Inputs for sealing a signer key into a [`BoundSignerEnvelope`].
pub struct SealBoundSignerInput<'a> {
    pub kek: &'a crate::policy::ClusterKek,
    pub signer_id: &'a str,
    pub suite: SignerSuite,
    pub secret_id: crate::identity::SecretId,
    pub version: u64,
    pub key_material: &'a [u8],
    pub now_ms: u64,
    pub entropy: crate::crypto::EnvelopeEntropy,
}

/// Compute `BLAKE3(SIGNER_KEY_COMMITMENT_DOMAIN || signer_id || suite_kind || key_material)`.
#[must_use]
pub fn compute_signer_key_commitment_hex(
    signer_id: &str,
    suite: &SignerSuite,
    key_material: &[u8],
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(SIGNER_KEY_COMMITMENT_DOMAIN);
    hasher = update_len_prefixed(hasher, signer_id.as_bytes());
    hasher = update_len_prefixed(hasher, suite.kind_label().as_bytes());
    hasher = update_len_prefixed(hasher, key_material);
    let digest = *hasher.finalize().as_bytes();
    crate::identity::encoding::encode_lower_hex(&digest)
}

/// Seal a Mantle Ed25519 quorum, Noble LMS/HSS, or Lattice UCAN signing key under `ClusterKek`.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] on validation or envelope encryption failure.
pub fn seal_bound_signer(
    input: SealBoundSignerInput<'_>,
) -> core::result::Result<BoundSignerEnvelope, crate::identity::SecretError> {
    crate::identity::validate_slug(crate::identity::FieldName("bound_signer.signer_id"), input.signer_id)?;
    input.suite.validate()?;
    input.secret_id.validate()?;
    if input.version == 0 {
        return Err(crate::identity::SecretError::validation("bound signer version must be >= 1"));
    }
    if input.key_material.is_empty() {
        return Err(crate::identity::SecretError::validation("bound signer key material must not be empty"));
    }
    let sealed_key_material = crate::crypto::seal_secret(crate::crypto::SealRequest {
        kek: input.kek,
        id: &input.secret_id,
        version: input.version,
        plaintext: input.key_material,
        now_ms: input.now_ms,
        entropy: input.entropy,
    })?;
    let key_commitment_hex = compute_signer_key_commitment_hex(input.signer_id, &input.suite, input.key_material);
    debug_assert!(input.version >= 1);
    debug_assert_eq!(key_commitment_hex.len(), 64);
    Ok(BoundSignerEnvelope {
        signer_id: alloc::string::String::from(input.signer_id),
        suite: input.suite,
        secret_id: input.secret_id,
        version: input.version,
        sealed_key_material,
        key_commitment_hex,
    })
}

fn validate_meta_field(
    field: crate::identity::FieldName<'_>,
    value: &str,
) -> core::result::Result<(), crate::identity::SecretError> {
    let has_invalid_length = value.is_empty() || value.len() > MAX_SIGNER_META_BYTES;
    let has_invalid_chars = !value.is_ascii() || value.trim() != value || value.bytes().any(|b| b.is_ascii_control());
    if has_invalid_length || has_invalid_chars {
        return Err(crate::identity::SecretError::validation(alloc::format!(
            "{} must be non-empty bounded trimmed ASCII",
            field.0
        )));
    }
    Ok(())
}
