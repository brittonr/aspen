use super::*;

#[test]
fn anti_substitution_matrix_enforces_strict_slot_isolation() {
    for candidate in RisingTideProvenanceClass::ALL {
        for required in RisingTideProvenanceClass::ALL {
            assert_eq!(
                candidate.can_satisfy(required),
                candidate == required,
                "candidate={candidate:?} required={required:?}"
            );
        }
    }
    assert!(
        !RisingTideProvenanceClass::LoopbackUnit.can_satisfy(RisingTideProvenanceClass::DeterministicChaosControlVm)
    );
    assert!(!RisingTideProvenanceClass::LoopbackUnit.can_satisfy(RisingTideProvenanceClass::FreshPhysicalHost));
    assert!(!RisingTideProvenanceClass::LoopbackUnit.can_satisfy(RisingTideProvenanceClass::CrossHostLive));
    assert!(
        !RisingTideProvenanceClass::CassetteReplay.can_satisfy(RisingTideProvenanceClass::DeterministicChaosControlVm)
    );
    assert!(!RisingTideProvenanceClass::CassetteReplay.can_satisfy(RisingTideProvenanceClass::FreshPhysicalHost));
    assert!(!RisingTideProvenanceClass::CassetteReplay.can_satisfy(RisingTideProvenanceClass::CrossHostLive));
    assert!(
        !RisingTideProvenanceClass::FreshPhysicalHost
            .can_satisfy(RisingTideProvenanceClass::DeterministicChaosControlVm)
    );
    assert!(!RisingTideProvenanceClass::FreshPhysicalHost.can_satisfy(RisingTideProvenanceClass::CrossHostLive));
}

#[test]
fn sign_verify_and_tamper_detection() {
    let key = test_signing_key(7);
    let generation = test_gen_hex("gen-1");
    let receipt = make_signed_receipt(&key, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "ba34236e6",
        host: "britton-desktop",
        generation: &generation,
        provenance_class: RisingTideProvenanceClass::DeterministicChaosControlVm,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1_700_000_000,
        ttl_secs: 3600,
    });

    let pinned_key = key.verifying_key();
    receipt.verify_signature_with_key(&pinned_key).expect("explicit verifying key matches");
    let verified_key = crate::surge::crypto::verify_receipt_integrity_and_trust(&receipt, &[pinned_key])
        .expect("pinned trust set verifies");
    assert_eq!(verified_key.to_bytes(), pinned_key.to_bytes());

    let other_key = test_signing_key(9);
    assert!(matches!(
        receipt.verify_signature_with_key(&other_key.verifying_key()),
        Err(RisingTideError::UntrustedSigner(_))
    ));
    assert!(matches!(
        crate::surge::crypto::verify_receipt_integrity_and_trust(&receipt, &[other_key.verifying_key()]),
        Err(RisingTideError::UntrustedSigner(_))
    ));

    let original_id = receipt.receipt_blake3();
    assert_eq!(original_id.len(), 64);
    assert!(receipt.canonical_signing_payload().starts_with(RISING_TIDE_RECEIPT_SIGNING_DOMAIN));

    // Length-prefixed canonical encoding prevents field-boundary ambiguity.
    let mut split_a = receipt.clone();
    split_a.repo = alloc::string::String::from("ab");
    split_a.git_rev = alloc::string::String::from("c");
    let mut split_b = receipt.clone();
    split_b.repo = alloc::string::String::from("a");
    split_b.git_rev = alloc::string::String::from("bc");
    assert_ne!(split_a.canonical_signing_payload(), split_b.canonical_signing_payload());

    // Tamper with git_rev -> signature verification fails and receipt ID changes.
    let mut tampered_rev = receipt.clone();
    tampered_rev.git_rev = alloc::string::String::from("deadbeef0");
    assert!(matches!(
        tampered_rev.verify_signature_with_key(&pinned_key),
        Err(RisingTideError::InvalidSignature(_))
    ));
    assert_ne!(tampered_rev.receipt_blake3(), original_id);

    // Tamper with status -> signature verification fails.
    let mut tampered_status = receipt.clone();
    tampered_status.status = RisingTideStatus::Failed;
    assert!(matches!(
        tampered_status.verify_signature_with_key(&pinned_key),
        Err(RisingTideError::InvalidSignature(_))
    ));

    // Tamper with non_claims -> signature verification fails.
    let mut tampered_nc = receipt.clone();
    tampered_nc.non_claims.push(alloc::string::String::from("extra"));
    assert!(matches!(
        tampered_nc.verify_signature_with_key(&pinned_key),
        Err(RisingTideError::InvalidSignature(_))
    ));

    // Uppercase hex digest rejected.
    let mut bad_hex = receipt.clone();
    bad_hex.generation_blake3 = generation.to_ascii_uppercase();
    assert!(matches!(bad_hex.validate_fields(), Err(RisingTideError::InvalidHexDigest { .. })));

    // Empty non_claims fails even before signing.
    let mut empty_nc = receipt;
    empty_nc.non_claims.clear();
    assert!(matches!(empty_nc.sign_with_key(&key), Err(RisingTideError::EmptyNonClaims)));
}
