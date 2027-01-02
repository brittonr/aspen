//! Shell bridge tests for `kamacite-preserves-packed-canonical-v2` `vein_envelope` and JSON
//! projections.
// r[verify molten.preserves.kamacite_envelope_canonical_v2]

use super::*;
use crate::kamacite_v2::*;

#[test]
fn iovalue_vein_envelope_matches_core_bytes_and_carries_exact_json_projection_digest() {
    let io_payload =
        record("rising-tide-receipt", vec![string("aspen.rising-tide.receipt.v1"), u64_value(42), true_value()]);
    let scope = EnvelopeScope {
        schema_id: "aspen.rising-tide.receipt.v1",
        domain_tag: "aspen.world.v2",
    };
    let sealed = seal_iovalue_vein_envelope(scope, &io_payload).expect("seal IOValue envelope");

    let core_payload = packed_from_iovalue(&io_payload).expect("convert to PackedValue");
    let core_sealed =
        molten_preserves_core::kamacite_v2::VeinEnvelope::seal(scope, core_payload).expect("seal core envelope");

    assert_eq!(sealed.canonical_bytes, core_sealed.canonical_bytes());
    assert_eq!(sealed.payload_digest, *core_sealed.payload_digest());
    assert_eq!(sealed.envelope_digest, *core_sealed.envelope_digest());

    let decoded =
        decode_iovalue_vein_envelope_for_schema(&sealed.canonical_bytes, scope).expect("decode IOValue envelope");
    assert_eq!(decoded, sealed);

    let projection = decoded.to_json_projection().expect("json projection");
    assert_eq!(projection.format, molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2);
    assert_eq!(projection.envelope_digest_blake3, sealed.envelope_digest.as_hex());
    assert_eq!(projection.payload_digest_blake3, sealed.payload_digest.as_hex());
    assert_eq!(projection.envelope_ref, sealed.envelope_digest.to_blake3_prefixed());

    let json_text = serde_json::to_string(&projection).expect("serialize projection");
    let reparsed: JsonEnvelopeProjection = serde_json::from_str(&json_text).expect("deserialize projection");
    assert_eq!(reparsed.envelope_digest_blake3, sealed.envelope_digest.as_hex());
}

#[test]
fn vein_envelope_denies_trailing_bytes_double_b3_and_tampered_bytes() {
    let io_payload = record("sample", vec![string("hello")]);
    let sealed = seal_iovalue_vein_envelope(
        EnvelopeScope {
            schema_id: "aspen.sample.v1",
            domain_tag: "aspen.domain.v2",
        },
        &io_payload,
    )
    .expect("seal");

    let mut trailing = sealed.canonical_bytes.clone();
    trailing.push(0x81);
    assert!(decode_iovalue_vein_envelope(&trailing).is_err());

    let mut mutated = sealed.canonical_bytes.clone();
    if let Some(pos) = mutated.windows(5).position(|window| window == b"hello") {
        mutated[pos] = b'j';
    }
    assert!(decode_iovalue_vein_envelope(&mutated).is_err());

    let hex = sealed.envelope_digest.as_hex();
    assert!(
        parse_canonical_blake3_hex(
            &format!("b3:b3:{hex}"),
            molten_preserves_core::kamacite_v2::DigestPrefixPolicy::OptionalSingleB3
        )
        .is_err()
    );
    assert!(
        parse_canonical_blake3_hex(
            &hex.to_ascii_uppercase(),
            molten_preserves_core::kamacite_v2::DigestPrefixPolicy::BareOnly
        )
        .is_err()
    );
    assert!(
        parse_canonical_blake3_hex(
            &format!("b3:{hex}"),
            molten_preserves_core::kamacite_v2::DigestPrefixPolicy::OptionalSingleB3
        )
        .is_ok()
    );
}
