//! Canonical `kamacite-preserves-packed-canonical-v2` `vein_envelope` encoding and fail-closed
//! decoding for [`RisingTideReceipt`].
// r[impl molten.preserves.kamacite_envelope_canonical_v2]
// r[impl molten.preserves.mantle_coord_and_rising_tide_envelopes]

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use molten_preserves_core::kamacite_v2::VeinEnvelope;
use molten_preserves_core::model::PackedValue;

use super::RISING_TIDE_RECEIPT_SCHEMA;
use super::RisingTideError;
use super::RisingTideProvenanceClass;
use super::RisingTideReceipt;
use super::RisingTideStatus;

/// Domain separation tag for Rising-Tide canonical Preserves v2 envelopes.
pub const RISING_TIDE_ENVELOPE_DOMAIN: &str = "aspen.rising-tide.envelope.v2";

/// Encodes a validated [`RisingTideReceipt`] into a canonical
/// `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
pub fn encode_rising_tide_receipt_envelope(receipt: &RisingTideReceipt) -> Result<VeinEnvelope, RisingTideError> {
    receipt.validate_fields()?;
    let payload = rising_tide_receipt_to_packed(receipt);
    VeinEnvelope::seal(RISING_TIDE_RECEIPT_SCHEMA, RISING_TIDE_ENVELOPE_DOMAIN, payload)
        .map_err(|error| RisingTideError::ParseError(alloc::format!("vein_envelope seal failed: {error}")))
}

/// Strictly decodes and validates a [`RisingTideReceipt`] from a canonical
/// `kamacite-preserves-packed-canonical-v2` `vein_envelope`.
pub fn decode_rising_tide_receipt_envelope(bytes: &[u8]) -> Result<(RisingTideReceipt, VeinEnvelope), RisingTideError> {
    let envelope = VeinEnvelope::decode_canonical_for_schema(
        bytes,
        RISING_TIDE_RECEIPT_SCHEMA,
        RISING_TIDE_ENVELOPE_DOMAIN,
        &VeinEnvelope::default_limits(),
    )
    .map_err(|error| RisingTideError::ParseError(alloc::format!("vein_envelope decode failed: {error}")))?;
    let receipt = rising_tide_receipt_from_packed(envelope.payload())?;
    receipt.validate_fields()?;
    Ok((receipt, envelope))
}

/// Strictly decodes a [`RisingTideReceipt`] from a canonical `vein_envelope` and verifies its
/// Ed25519 signature strictly against the externally pinned `expected_verifying_key` (never
/// trusting a self-supplied signer key).
pub fn decode_and_verify_rising_tide_receipt_envelope(
    bytes: &[u8],
    expected_verifying_key: &ed25519_dalek::VerifyingKey,
) -> Result<(RisingTideReceipt, VeinEnvelope), RisingTideError> {
    let (receipt, envelope) = decode_rising_tide_receipt_envelope(bytes)?;
    let expected_key_id = super::verifying_key_id(expected_verifying_key);
    if !molten_preserves_core::kamacite_v2::constant_time_eq(
        receipt.signer_key_id.as_bytes(),
        expected_key_id.as_bytes(),
    ) {
        return Err(RisingTideError::UntrustedSigner(receipt.signer_key_id));
    }
    super::crypto::verify_ed25519_strict(
        expected_verifying_key,
        &receipt.canonical_signing_payload(),
        &receipt.signature_hex,
    )?;
    Ok((receipt, envelope))
}

fn rising_tide_receipt_to_packed(receipt: &RisingTideReceipt) -> PackedValue {
    PackedValue::symbol_record("rising-tide-receipt-v1", vec![
        PackedValue::string(&receipt.schema),
        PackedValue::string(&receipt.repo),
        PackedValue::string(&receipt.git_rev),
        PackedValue::string(&receipt.host),
        PackedValue::string(&receipt.arch),
        PackedValue::string(&receipt.generation_blake3),
        PackedValue::string(receipt.provenance_class.as_str()),
        PackedValue::string(receipt.status.as_str()),
        opt_str(receipt.profile.as_deref()),
        opt_str(receipt.replay_digest_blake3.as_deref()),
        opt_str(receipt.guest_image_closure_digest.as_deref()),
        PackedValue::Sequence(receipt.non_claims.iter().map(|s| PackedValue::string(s)).collect()),
        PackedValue::from(receipt.recorded_at_unix_secs),
        PackedValue::from(receipt.fabric_logical_tick),
        PackedValue::from(receipt.ttl_secs),
        PackedValue::string(&receipt.signer_key_id),
        PackedValue::string(&receipt.signature_hex),
    ])
}

fn rising_tide_receipt_from_packed(value: &PackedValue) -> Result<RisingTideReceipt, RisingTideError> {
    let fields = value
        .symbol_record_fields("rising-tide-receipt-v1", 17)
        .ok_or_else(|| RisingTideError::ParseError(String::from("expected rising-tide-receipt-v1 record")))?;
    let provenance_class: RisingTideProvenanceClass = req_str(&fields[6], "provenance_class")?.parse()?;
    let status: RisingTideStatus = req_str(&fields[7], "status")?.parse()?;
    Ok(RisingTideReceipt {
        schema: req_str(&fields[0], "schema")?,
        repo: req_str(&fields[1], "repo")?,
        git_rev: req_str(&fields[2], "git_rev")?,
        host: req_str(&fields[3], "host")?,
        arch: req_str(&fields[4], "arch")?,
        generation_blake3: req_str(&fields[5], "generation_blake3")?,
        provenance_class,
        status,
        profile: req_opt_str(&fields[8], "profile")?,
        replay_digest_blake3: req_opt_str(&fields[9], "replay_digest_blake3")?,
        guest_image_closure_digest: req_opt_str(&fields[10], "guest_image_closure_digest")?,
        non_claims: req_str_seq(&fields[11], "non_claims")?,
        recorded_at_unix_secs: req_u64(&fields[12], "recorded_at_unix_secs")?,
        fabric_logical_tick: req_u64(&fields[13], "fabric_logical_tick")?,
        ttl_secs: req_u64(&fields[14], "ttl_secs")?,
        signer_key_id: req_str(&fields[15], "signer_key_id")?,
        signature_hex: req_str(&fields[16], "signature_hex")?,
    })
}

fn opt_str(value: Option<&str>) -> PackedValue {
    match value {
        None => PackedValue::symbol_record("none", Vec::new()),
        Some(text) => PackedValue::symbol_record("some", vec![PackedValue::string(text)]),
    }
}

fn req_str(value: &PackedValue, label: &'static str) -> Result<String, RisingTideError> {
    value
        .as_str()
        .map(String::from)
        .ok_or_else(|| RisingTideError::ParseError(alloc::format!("expected string for {label}")))
}

fn req_opt_str(value: &PackedValue, label: &'static str) -> Result<Option<String>, RisingTideError> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let fields = value
        .symbol_record_fields("some", 1)
        .ok_or_else(|| RisingTideError::ParseError(alloc::format!("expected optional string for {label}")))?;
    req_str(&fields[0], label).map(Some)
}

fn req_str_seq(value: &PackedValue, label: &'static str) -> Result<Vec<String>, RisingTideError> {
    let PackedValue::Sequence(items) = value else {
        return Err(RisingTideError::ParseError(alloc::format!("expected sequence for {label}")));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(req_str(item, label)?);
    }
    Ok(out)
}

fn req_u64(value: &PackedValue, label: &'static str) -> Result<u64, RisingTideError> {
    match value {
        PackedValue::SignedInteger(integer) => integer
            .to_i128()
            .and_then(|num| u64::try_from(num).ok())
            .ok_or_else(|| RisingTideError::ParseError(alloc::format!("expected u64 for {label}"))),
        _ => Err(RisingTideError::ParseError(alloc::format!("expected u64 for {label}"))),
    }
}
