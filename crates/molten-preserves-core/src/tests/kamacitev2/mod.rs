//! Unit tests for `kamacite-preserves-packed-canonical-v2` `vein_envelope` framing,
//! canonical lowercase 64-hex BLAKE3 digest validation, and domain-separated hashing.
// r[verify molten.preserves.kamacite_envelope_canonical_v2]

use crate::kamacite_v2::*;

fn sample_payload() -> crate::model::PackedValue {
    let mut dict = crate::model::collections::PackedDictionary::new();
    dict.insert(crate::model::PackedValue::symbol("zeta"), crate::model::PackedValue::from(2_u64));
    dict.insert(crate::model::PackedValue::symbol("alpha"), crate::model::PackedValue::string("canonical"));
    crate::model::PackedValue::symbol_record("world-receipt", alloc::vec![
        crate::model::PackedValue::string("aspen.world.receipt.v2"),
        crate::model::PackedValue::Dictionary(dict),
        crate::model::PackedValue::Boolean(true),
    ])
}

#[test]
fn vein_envelope_round_trips_byte_identically_with_stable_blake3_identity() {
    let payload = sample_payload();
    let scope = EnvelopeScope {
        schema_id: "aspen.rising-tide.receipt.v1",
        domain_tag: "aspen.world-receipt.v2",
    };
    let sealed = VeinEnvelope::seal(scope, payload.clone()).expect("seal canonical envelope");
    let wire = sealed.to_canonical_bytes();

    let decoded = VeinEnvelope::decode_canonical_for_schema(&wire, scope, &VeinEnvelope::default_limits())
        .expect("decode canonical envelope");

    assert_eq!(decoded.format(), KAMACITE_PRESERVES_FORMAT_V2);
    assert_eq!(decoded.payload(), &payload);
    assert_eq!(decoded.payload_digest(), sealed.payload_digest());
    assert_eq!(decoded.envelope_digest(), sealed.envelope_digest());
    assert_eq!(decoded.canonical_bytes(), wire.as_slice());

    let resealed = VeinEnvelope::seal(
        EnvelopeScope {
            schema_id: decoded.schema_id(),
            domain_tag: decoded.domain_tag(),
        },
        decoded.payload().clone(),
    )
    .expect("reseal");
    assert_eq!(resealed.canonical_bytes(), wire.as_slice());
    assert_eq!(resealed.envelope_digest(), sealed.envelope_digest());
    assert_eq!(resealed.payload_digest(), sealed.payload_digest());
    assert_eq!(resealed.envelope_digest().as_hex().len(), BLAKE3_HEX_LEN);
}

#[test]
fn domain_separation_produces_distinct_digests_for_same_payload() {
    let payload = sample_payload();
    let env_a = VeinEnvelope::seal(
        EnvelopeScope {
            schema_id: "aspen.schema.v1",
            domain_tag: "domain.alpha",
        },
        payload.clone(),
    )
    .expect("seal a");
    let env_b = VeinEnvelope::seal(
        EnvelopeScope {
            schema_id: "aspen.schema.v1",
            domain_tag: "domain.beta",
        },
        payload.clone(),
    )
    .expect("seal b");
    let env_c = VeinEnvelope::seal(
        EnvelopeScope {
            schema_id: "aspen.schema.v2",
            domain_tag: "domain.alpha",
        },
        payload.clone(),
    )
    .expect("seal c");

    assert_ne!(env_a.payload_digest(), env_b.payload_digest());
    assert_ne!(env_a.payload_digest(), env_c.payload_digest());
    assert_ne!(env_a.envelope_digest(), env_b.envelope_digest());

    let d1 = domain_value_digest("domain.one", &payload);
    let d2 = domain_value_digest("domain.two", &payload);
    assert_ne!(d1, d2);

    let key = [0x42_u8; 32];
    let mac1 = keyed_domain_mac("domain.mac.one", &key, b"payload");
    let mac2 = keyed_domain_mac("domain.mac.two", &key, b"payload");
    assert_ne!(mac1, mac2);
}

#[test]
fn canonical_digest_validation_rejects_uppercase_duplicate_prefixes_and_malformed_hex() {
    let valid_hex = CanonicalBlake3Hex::of_bytes(b"aspen").as_hex().to_owned();
    let upper_hex = valid_hex.to_ascii_uppercase();
    let single_b3 = alloc::format!("b3:{valid_hex}");
    let double_b3 = alloc::format!("b3:b3:{valid_hex}");
    let single_blake3 = alloc::format!("blake3:{valid_hex}");
    let double_blake3 = alloc::format!("blake3:blake3:{valid_hex}");
    let mixed_prefix = alloc::format!("b3:blake3:{valid_hex}");

    assert_eq!(CanonicalBlake3Hex::parse_bare(&valid_hex).expect("valid bare").as_hex(), valid_hex);
    assert_eq!(
        CanonicalBlake3Hex::parse_with_policy(&single_b3, DigestPrefixPolicy::OptionalSingleB3)
            .expect("single b3 allowed")
            .as_hex(),
        valid_hex
    );
    assert_eq!(
        CanonicalBlake3Hex::parse_with_policy(&single_b3, DigestPrefixPolicy::RequiredB3)
            .expect("required b3")
            .to_b3_prefixed(),
        single_b3
    );
    assert_eq!(
        CanonicalBlake3Hex::parse_with_policy(&single_blake3, DigestPrefixPolicy::RequiredBlake3)
            .expect("required blake3")
            .to_blake3_prefixed(),
        single_blake3
    );

    assert_eq!(CanonicalBlake3Hex::parse_bare(""), Err(CanonicalDigestError::Empty));
    assert_eq!(CanonicalBlake3Hex::parse_bare(&upper_hex), Err(CanonicalDigestError::UppercaseHex));
    assert_eq!(CanonicalBlake3Hex::parse_bare(&single_b3), Err(CanonicalDigestError::UnexpectedPrefix));
    assert_eq!(CanonicalBlake3Hex::parse_bare(&double_b3), Err(CanonicalDigestError::DuplicatePrefix));
    assert_eq!(
        CanonicalBlake3Hex::parse_with_policy(&double_b3, DigestPrefixPolicy::OptionalSingleB3),
        Err(CanonicalDigestError::DuplicatePrefix)
    );
    assert_eq!(
        CanonicalBlake3Hex::parse_with_policy(&double_blake3, DigestPrefixPolicy::RequiredBlake3),
        Err(CanonicalDigestError::DuplicatePrefix)
    );
    assert_eq!(
        CanonicalBlake3Hex::parse_with_policy(&mixed_prefix, DigestPrefixPolicy::OptionalSingleB3),
        Err(CanonicalDigestError::DuplicatePrefix)
    );
    assert_eq!(
        CanonicalBlake3Hex::parse_with_policy(&alloc::format!("b3:{upper_hex}"), DigestPrefixPolicy::OptionalSingleB3),
        Err(CanonicalDigestError::UppercaseHex)
    );
    assert_eq!(CanonicalBlake3Hex::parse_bare(&valid_hex[..63]), Err(CanonicalDigestError::InvalidLength));
    assert_eq!(
        CanonicalBlake3Hex::parse_bare(&alloc::format!("{}g", &valid_hex[..63])),
        Err(CanonicalDigestError::InvalidHexChar)
    );
}

fn non_canonical_dict_envelope_bytes(payload_digest_hex: &str) -> alloc::vec::Vec<u8> {
    debug_assert!(!payload_digest_hex.is_empty());
    let mut non_canonical_dict = alloc::vec::Vec::new();
    non_canonical_dict.push(crate::tags::DICTIONARY);
    non_canonical_dict.extend_from_slice(&crate::writer::encode_canonical(&crate::model::PackedValue::symbol("zeta")));
    non_canonical_dict.extend_from_slice(&crate::writer::encode_canonical(&crate::model::PackedValue::from(2_u64)));
    non_canonical_dict.extend_from_slice(&crate::writer::encode_canonical(&crate::model::PackedValue::symbol("beta")));
    non_canonical_dict
        .extend_from_slice(&crate::writer::encode_canonical(&crate::model::PackedValue::string("canonical")));
    non_canonical_dict.push(crate::tags::END);
    let mut manual_env = alloc::vec::Vec::new();
    manual_env.push(crate::tags::RECORD);
    manual_env.extend_from_slice(&crate::writer::encode_canonical(&crate::model::PackedValue::symbol(
        VEIN_ENVELOPE_RECORD_LABEL,
    )));
    manual_env.extend_from_slice(&crate::writer::encode_canonical(&crate::model::PackedValue::string(
        KAMACITE_PRESERVES_FORMAT_V2,
    )));
    manual_env.extend_from_slice(&crate::writer::encode_canonical(&crate::model::PackedValue::string("aspen.test.v1")));
    manual_env
        .extend_from_slice(&crate::writer::encode_canonical(&crate::model::PackedValue::string("aspen.test.domain")));
    manual_env.extend_from_slice(&non_canonical_dict);
    manual_env
        .extend_from_slice(&crate::writer::encode_canonical(&crate::model::PackedValue::string(payload_digest_hex)));
    manual_env.push(crate::tags::END);
    debug_assert_eq!(manual_env.first().copied(), Some(crate::tags::RECORD));
    debug_assert_eq!(manual_env.last().copied(), Some(crate::tags::END));
    manual_env
}

fn envelope_record(payload: crate::model::PackedValue, digest: &str) -> alloc::vec::Vec<u8> {
    let value = crate::model::PackedValue::symbol_record(VEIN_ENVELOPE_RECORD_LABEL, alloc::vec![
        crate::model::PackedValue::string(KAMACITE_PRESERVES_FORMAT_V2),
        crate::model::PackedValue::string("aspen.test.v1"),
        crate::model::PackedValue::string("aspen.test.domain"),
        payload,
        crate::model::PackedValue::string(digest),
    ]);
    crate::writer::encode_canonical(&value)
}

fn assert_invalid_payload_and_digest_envelopes_rejected(sealed: &VeinEnvelope, limits: &crate::reader::DecodeLimits) {
    let upper_bytes = envelope_record(sample_payload(), &sealed.payload_digest().as_hex().to_ascii_uppercase());
    assert_eq!(
        VeinEnvelope::decode_canonical(&upper_bytes, limits),
        Err(VeinEnvelopeError::InvalidPayloadDigest(CanonicalDigestError::UppercaseHex))
    );

    let double_b3 = alloc::format!("b3:b3:{}", sealed.payload_digest().as_hex());
    let double_b3_bytes = envelope_record(sample_payload(), &double_b3);
    assert_eq!(
        VeinEnvelope::decode_canonical(&double_b3_bytes, limits),
        Err(VeinEnvelopeError::InvalidPayloadDigest(CanonicalDigestError::DuplicatePrefix))
    );

    let mutated_bytes =
        envelope_record(crate::model::PackedValue::string("mutated-payload"), sealed.payload_digest().as_hex());
    assert!(matches!(
        VeinEnvelope::decode_canonical(&mutated_bytes, limits),
        Err(VeinEnvelopeError::PayloadDigestMismatch { .. })
    ));
}

#[test]
fn vein_envelope_rejects_trailing_bytes_non_canonical_ordering_uppercase_and_tampered_payload() {
    let sealed = VeinEnvelope::seal(
        EnvelopeScope {
            schema_id: "aspen.test.v1",
            domain_tag: "aspen.test.domain",
        },
        sample_payload(),
    )
    .expect("seal");
    let limits = VeinEnvelope::default_limits();

    // 1. Trailing garbage byte denies fail-closed.
    let mut with_trailing = sealed.to_canonical_bytes();
    with_trailing.push(0x00);
    assert_eq!(
        VeinEnvelope::decode_canonical(&with_trailing, &limits),
        Err(VeinEnvelopeError::Decode(crate::reader::failure::DecodeError::TrailingBytes))
    );

    // 2. Non-canonical dictionary key ordering denies fail-closed ("zeta" > "beta" in byte order).
    let manual_env = non_canonical_dict_envelope_bytes(sealed.payload_digest().as_hex());
    assert_eq!(
        VeinEnvelope::decode_canonical(&manual_env, &limits),
        Err(VeinEnvelopeError::Decode(crate::reader::failure::DecodeError::UnsortedElements))
    );

    // 3-5. Uppercase digest, double `b3:b3:` prefix, and mutated payload deny fail-closed.
    assert_invalid_payload_and_digest_envelopes_rejected(&sealed, &limits);

    // 6. Wrong schema or domain denies fail-closed.
    assert!(matches!(
        VeinEnvelope::decode_canonical_for_schema(
            sealed.canonical_bytes(),
            EnvelopeScope {
                schema_id: "aspen.wrong.v1",
                domain_tag: "aspen.test.domain",
            },
            &limits
        ),
        Err(VeinEnvelopeError::SchemaMismatch { .. })
    ));
    assert!(matches!(
        VeinEnvelope::decode_canonical_for_schema(
            sealed.canonical_bytes(),
            EnvelopeScope {
                schema_id: "aspen.test.v1",
                domain_tag: "aspen.wrong.domain",
            },
            &limits
        ),
        Err(VeinEnvelopeError::DomainMismatch { .. })
    ));

    // 7. Ad-hoc JSON bytes never decode as a vein_envelope.
    let json_bytes = alloc::string::String::from(r#"{"schema":"aspen.test.v1"}"#);
    assert!(matches!(
        VeinEnvelope::decode_canonical(json_bytes.as_bytes(), &limits),
        Err(VeinEnvelopeError::Decode(_))
    ));
}
