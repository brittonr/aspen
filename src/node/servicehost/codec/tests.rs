#[test]
fn exact_bundle_reference_rejects_tampering() {
    let bundle = super::Bundle {
        services: vec![],
        replacements: vec![],
    };
    assert!(super::encode(&bundle).is_err());
    let expected = crate::codec::content_ref_from_bytes(b"previous admitted bundle");
    let other = crate::codec::record("node-service-host-bundle-v1", vec![
        crate::codec::sequence(vec![]),
        crate::codec::sequence(vec![crate::codec::string("tampered")]),
    ]);
    let changed = crate::codec::canonical_bytes(&other).expect("tampered canonical bytes");
    assert!(super::decode(&changed, &expected).is_err());
}

#[test]
fn recomputing_reference_does_not_admit_wrong_schema_or_trailing_bytes() {
    let value = crate::codec::record("node-service-host-bundle-v2", vec![
        crate::codec::sequence(vec![]),
        crate::codec::sequence(vec![]),
    ]);
    let bytes = crate::codec::canonical_bytes(&value).expect("canonical wrong schema");
    let reference = crate::codec::content_ref_from_bytes(&bytes);
    assert!(super::decode(&bytes, &reference).is_err());
    let bundle = super::Bundle {
        services: vec![],
        replacements: vec![],
    };
    let value = super::wire::Wire::encode(&bundle).expect("raw empty wire bundle");
    let mut bytes = crate::codec::canonical_bytes(&value).expect("raw bytes");
    let reference = crate::codec::content_ref_from_bytes(&bytes);
    assert!(super::decode(&bytes, &reference).is_err());
    bytes.extend(crate::codec::canonical_bytes(&value).expect("second value"));
    let reference = crate::codec::content_ref_from_bytes(&bytes);
    assert!(super::decode(&bytes, &reference).is_err());
}

#[test]
fn bounded_collections_and_unknown_enum_cannot_materialize() {
    let sequence = crate::codec::sequence((0..257).map(|_| crate::codec::string("argument")).collect());
    assert!(<Vec<String> as super::wire::Wire>::decode(&sequence).is_err());
    let unknown = crate::codec::string("not-a-native-host-policy");
    assert!(<crate::system_extension::OverloadPolicy as super::wire::Wire>::decode(&unknown).is_err());
}

#[test]
fn references_are_exact_and_canonical_not_display_names() {
    assert!(super::wire::field(&crate::codec::string("latest"), "source_gate_ref").is_err());
    assert!(super::wire::field(&crate::codec::string("blake3:ABCDEF"), "manifest_ref").is_err());
    let reference = crate::codec::content_ref_from_bytes(b"actual materialized input");
    assert!(super::wire::field(&crate::codec::string(&reference), "manifest_ref").is_ok());
}
