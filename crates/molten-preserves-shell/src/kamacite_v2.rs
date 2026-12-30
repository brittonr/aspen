//! `std` Preserves shell bridge for `kamacite-preserves-packed-canonical-v2` `vein_envelope`
//! framing and lossless operator-inspection JSON projections.
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

use super::*;

/// Verified `IOValue`-backed Kamacite Preserves v2 `vein_envelope` produced or decoded through the
/// `#![no_std]` `molten-preserves-core` kernel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IoVeinEnvelope {
    pub schema_id: String,
    pub domain_tag: String,
    pub payload: IoValue,
    pub payload_digest: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
    pub envelope_digest: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
    pub canonical_bytes: Vec<u8>,
}

impl IoVeinEnvelope {
    /// Produces a lossless inspection JSON projection carrying the exact canonical Preserves
    /// digests without ever hashing JSON text.
    pub fn to_json_projection(&self) -> Result<JsonEnvelopeProjection> {
        let canonical_byte_len = u64::try_from(self.canonical_bytes.len())
            .map_err(|_| MoltenError::invalid_harness("vein_envelope byte length exceeds u64"))?;
        Ok(JsonEnvelopeProjection {
            format: molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2.to_owned(),
            schema_id: self.schema_id.clone(),
            domain_tag: self.domain_tag.clone(),
            payload_digest_blake3: self.payload_digest.as_hex().to_owned(),
            envelope_digest_blake3: self.envelope_digest.as_hex().to_owned(),
            envelope_ref: self.envelope_digest.to_blake3_prefixed(),
            canonical_byte_len,
            preserves_text: to_text(&self.payload)?,
        })
    }
}

/// Human-inspectable JSON projection derived losslessly from a canonical `vein_envelope`.
///
/// The digests carried here are strictly computed over the canonical Preserves binary bytes; JSON
/// text is never used as a hash preimage.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonEnvelopeProjection {
    pub format: String,
    pub schema_id: String,
    pub domain_tag: String,
    pub payload_digest_blake3: String,
    pub envelope_digest_blake3: String,
    pub envelope_ref: String,
    pub canonical_byte_len: u64,
    pub preserves_text: String,
}

/// Validates a BLAKE3 hexadecimal digest string under `policy` through `molten-preserves-core`.
pub fn parse_canonical_blake3_hex(
    raw: &str,
    policy: molten_preserves_core::kamacite_v2::DigestPrefixPolicy,
) -> Result<molten_preserves_core::kamacite_v2::CanonicalBlake3Hex> {
    molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_with_policy(raw, policy)
        .map_err(MoltenError::from_kernel)
}

/// Seals a `preserves::IOValue` into a canonical `kamacite-preserves-packed-canonical-v2`
/// `vein_envelope` via `molten-preserves-core`.
pub fn seal_iovalue_vein_envelope(schema_id: &str, domain_tag: &str, payload: &IoValue) -> Result<IoVeinEnvelope> {
    let packed_payload = packed_from_iovalue(payload)?;
    let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::seal(schema_id, domain_tag, packed_payload)
        .map_err(MoltenError::from_kernel)?;
    io_envelope_from_core(envelope)
}

/// Strictly decodes and verifies a canonical `kamacite-preserves-packed-canonical-v2`
/// `vein_envelope` into an [`IoVeinEnvelope`].
pub fn decode_iovalue_vein_envelope(bytes: &[u8]) -> Result<IoVeinEnvelope> {
    let limits = molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits();
    let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical(bytes, &limits)
        .map_err(MoltenError::from_kernel)?;
    io_envelope_from_core(envelope)
}

/// Strictly decodes and verifies a canonical `vein_envelope` requiring exact `expected_schema` and
/// `expected_domain` matches.
pub fn decode_iovalue_vein_envelope_for_schema(
    bytes: &[u8],
    expected_schema: &str,
    expected_domain: &str,
) -> Result<IoVeinEnvelope> {
    let limits = molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits();
    let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
        bytes,
        expected_schema,
        expected_domain,
        &limits,
    )
    .map_err(MoltenError::from_kernel)?;
    io_envelope_from_core(envelope)
}

fn io_envelope_from_core(envelope: molten_preserves_core::kamacite_v2::VeinEnvelope) -> Result<IoVeinEnvelope> {
    let payload = iovalue_from_packed(envelope.payload())?;
    Ok(IoVeinEnvelope {
        schema_id: envelope.schema_id().to_owned(),
        domain_tag: envelope.domain_tag().to_owned(),
        payload,
        payload_digest: envelope.payload_digest().clone(),
        envelope_digest: envelope.envelope_digest().clone(),
        canonical_bytes: envelope.to_canonical_bytes(),
    })
}
