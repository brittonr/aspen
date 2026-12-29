//! Canonical `kamacite-preserves-packed-canonical-v2` `vein_envelope` schemas for
//! `source-gate-trust` and attested-store root delegations.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use molten_preserves_core::kamacite_v2::CanonicalBlake3Hex;
use molten_preserves_core::kamacite_v2::VeinEnvelope;
use molten_preserves_core::model::PackedValue;
use molten_preserves_core::writer::encode_canonical;

use super::error::NobleAdmitError;

pub const SOURCE_GATE_TRUST_ENVELOPE_SCHEMA: &str = "aspen.source-gate-trust.v2";
pub const SOURCE_GATE_TRUST_ENVELOPE_DOMAIN: &str = "aspen.source-gate-trust.envelope.v2";
pub const SOURCE_GATE_TRUST_SIGNING_DOMAIN: &str = "aspen.source-gate-trust.sig.v2";

pub const STORE_ATTESTATION_ENVELOPE_SCHEMA: &str = "aspen.noble-admit.store-anchor-attestation.v1";
pub const STORE_ATTESTATION_ENVELOPE_DOMAIN: &str = "aspen.noble-admit.store-anchor.envelope.v1";
pub const STORE_ATTESTATION_SIGNING_DOMAIN: &str = "aspen.noble-admit.store-anchor.sig.v1";

const MAX_SIGNATURE_BYTES: usize = 8_192;

/// Untrusted `source-gate-trust` claims decoded from a canonical Preserves v2 `vein_envelope`.
///
/// `claimed_signer_pubkey` is treated strictly as an untrusted hint to identify which pinned root
/// to check; signature verification ALWAYS executes against `&PinnedTrustRoot`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceGateTrustClaims {
    pub host: String,
    pub molten_bin_path: String,
    pub molten_bin_blake3: CanonicalBlake3Hex,
    pub fleet_tcb_ca_dir: String,
    pub fleet_tcb_pins_blake3: CanonicalBlake3Hex,
    pub claimed_signer_pubkey: [u8; 32],
    pub signature: Vec<u8>,
}

impl SourceGateTrustClaims {
    /// Validates structural invariants of the claims before sealing or admission.
    pub fn validate(&self) -> Result<(), NobleAdmitError> {
        validate_clean_non_empty(&self.host, "host")?;
        validate_clean_abs_path(&self.molten_bin_path, "molten_bin_path")?;
        validate_clean_abs_path(&self.fleet_tcb_ca_dir, "fleet_tcb_ca_dir")?;
        validate_signature_bytes(&self.signature)?;
        Ok(())
    }

    /// Canonical domain-separated Preserves binary signing message covering every claim field
    /// except `signature`.
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        let body = PackedValue::symbol_record("source-gate-trust-signing-v2", vec![
            PackedValue::string(SOURCE_GATE_TRUST_SIGNING_DOMAIN),
            PackedValue::string(SOURCE_GATE_TRUST_ENVELOPE_SCHEMA),
            PackedValue::string(&self.host),
            PackedValue::string(&self.molten_bin_path),
            PackedValue::string(self.molten_bin_blake3.as_hex()),
            PackedValue::string(&self.fleet_tcb_ca_dir),
            PackedValue::string(self.fleet_tcb_pins_blake3.as_hex()),
            PackedValue::ByteString(self.claimed_signer_pubkey.to_vec()),
        ]);
        encode_canonical(&body)
    }

    pub(super) fn to_packed(&self) -> PackedValue {
        PackedValue::symbol_record("source-gate-trust-v2", vec![
            PackedValue::string(&self.host),
            PackedValue::string(&self.molten_bin_path),
            PackedValue::string(self.molten_bin_blake3.as_hex()),
            PackedValue::string(&self.fleet_tcb_ca_dir),
            PackedValue::string(self.fleet_tcb_pins_blake3.as_hex()),
            PackedValue::ByteString(self.claimed_signer_pubkey.to_vec()),
            PackedValue::ByteString(self.signature.clone()),
        ])
    }

    pub(super) fn from_packed(value: &PackedValue) -> Result<Self, NobleAdmitError> {
        let fields = value
            .symbol_record_fields("source-gate-trust-v2", 7)
            .ok_or(NobleAdmitError::MalformedClaim("expected source-gate-trust-v2 record"))?;
        let host = req_str(&fields[0], "host")?;
        let molten_bin_path = req_str(&fields[1], "molten_bin_path")?;
        let molten_bin_blake3 =
            CanonicalBlake3Hex::parse_bare(&req_str(&fields[2], "molten_bin_blake3")?).map_err(|error| {
                NobleAdmitError::InvalidDigest {
                    field: "molten_bin_blake3",
                    error,
                }
            })?;
        let fleet_tcb_ca_dir = req_str(&fields[3], "fleet_tcb_ca_dir")?;
        let fleet_tcb_pins_blake3 = CanonicalBlake3Hex::parse_bare(&req_str(&fields[4], "fleet_tcb_pins_blake3")?)
            .map_err(|error| NobleAdmitError::InvalidDigest {
                field: "fleet_tcb_pins_blake3",
                error,
            })?;
        let claimed_signer_pubkey = req_bytes32(&fields[5], "claimed_signer_pubkey")?;
        let signature = req_byte_vec(&fields[6], "signature")?;
        let claims = Self {
            host,
            molten_bin_path,
            molten_bin_blake3,
            fleet_tcb_ca_dir,
            fleet_tcb_pins_blake3,
            claimed_signer_pubkey,
            signature,
        };
        claims.validate()?;
        Ok(claims)
    }
}

/// Canonical attestation delegating a store-hosted root public key from a compiled TCB parent
/// anchor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreAnchorAttestationClaims {
    pub store_anchor_label: String,
    pub attested_public_key_bytes: [u8; 32],
    pub parent_signer_pubkey: [u8; 32],
    pub signature: Vec<u8>,
}

impl StoreAnchorAttestationClaims {
    /// Canonical domain-separated Preserves binary signing message signed by the compiled parent
    /// anchor.
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        let body = PackedValue::symbol_record("store-anchor-attestation-signing-v1", vec![
            PackedValue::string(STORE_ATTESTATION_SIGNING_DOMAIN),
            PackedValue::string(STORE_ATTESTATION_ENVELOPE_SCHEMA),
            PackedValue::string(&self.store_anchor_label),
            PackedValue::ByteString(self.attested_public_key_bytes.to_vec()),
            PackedValue::ByteString(self.parent_signer_pubkey.to_vec()),
        ]);
        encode_canonical(&body)
    }

    pub(super) fn to_packed(&self) -> PackedValue {
        PackedValue::symbol_record("store-anchor-attestation-v1", vec![
            PackedValue::string(&self.store_anchor_label),
            PackedValue::ByteString(self.attested_public_key_bytes.to_vec()),
            PackedValue::ByteString(self.parent_signer_pubkey.to_vec()),
            PackedValue::ByteString(self.signature.clone()),
        ])
    }

    pub(super) fn from_packed(value: &PackedValue) -> Result<Self, NobleAdmitError> {
        let fields = value
            .symbol_record_fields("store-anchor-attestation-v1", 4)
            .ok_or(NobleAdmitError::MalformedClaim("expected store-anchor-attestation-v1 record"))?;
        let store_anchor_label = req_str(&fields[0], "store_anchor_label")?;
        validate_clean_non_empty(&store_anchor_label, "store_anchor_label")?;
        let attested_public_key_bytes = req_bytes32(&fields[1], "attested_public_key_bytes")?;
        let parent_signer_pubkey = req_bytes32(&fields[2], "parent_signer_pubkey")?;
        let signature = req_byte_vec(&fields[3], "signature")?;
        validate_signature_bytes(&signature)?;
        Ok(Self {
            store_anchor_label,
            attested_public_key_bytes,
            parent_signer_pubkey,
            signature,
        })
    }
}

/// Seals validated [`SourceGateTrustClaims`] inside a canonical
/// `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
pub fn seal_source_gate_trust_envelope(claims: &SourceGateTrustClaims) -> Result<VeinEnvelope, NobleAdmitError> {
    claims.validate()?;
    Ok(VeinEnvelope::seal(
        SOURCE_GATE_TRUST_ENVELOPE_SCHEMA,
        SOURCE_GATE_TRUST_ENVELOPE_DOMAIN,
        claims.to_packed(),
    )?)
}

/// Seals [`StoreAnchorAttestationClaims`] inside a canonical
/// `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
pub fn seal_store_anchor_attestation_envelope(
    claims: &StoreAnchorAttestationClaims,
) -> Result<VeinEnvelope, NobleAdmitError> {
    validate_clean_non_empty(&claims.store_anchor_label, "store_anchor_label")?;
    validate_signature_bytes(&claims.signature)?;
    Ok(VeinEnvelope::seal(
        STORE_ATTESTATION_ENVELOPE_SCHEMA,
        STORE_ATTESTATION_ENVELOPE_DOMAIN,
        claims.to_packed(),
    )?)
}

fn validate_clean_non_empty(value: &str, field: &'static str) -> Result<(), NobleAdmitError> {
    if value.trim().is_empty() || value.bytes().any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f) {
        return Err(NobleAdmitError::MalformedClaim(field));
    }
    Ok(())
}

fn validate_clean_abs_path(path: &str, field: &'static str) -> Result<(), NobleAdmitError> {
    validate_clean_non_empty(path, field)?;
    if !path.starts_with('/') || path.split('/').any(|seg| seg == "..") {
        return Err(NobleAdmitError::MalformedClaim(field));
    }
    Ok(())
}

fn validate_signature_bytes(signature: &[u8]) -> Result<(), NobleAdmitError> {
    if signature.is_empty() || signature.len() > MAX_SIGNATURE_BYTES {
        return Err(NobleAdmitError::MalformedClaim("signature length out of bounds"));
    }
    Ok(())
}

fn req_str(value: &PackedValue, field: &'static str) -> Result<String, NobleAdmitError> {
    value.as_str().map(String::from).ok_or(NobleAdmitError::MalformedClaim(field))
}

fn req_byte_vec(value: &PackedValue, field: &'static str) -> Result<Vec<u8>, NobleAdmitError> {
    match value {
        PackedValue::ByteString(bytes) => Ok(bytes.clone()),
        _ => Err(NobleAdmitError::MalformedClaim(field)),
    }
}

fn req_bytes32(value: &PackedValue, field: &'static str) -> Result<[u8; 32], NobleAdmitError> {
    let bytes = req_byte_vec(value, field)?;
    <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| NobleAdmitError::MalformedClaim(field))
}
