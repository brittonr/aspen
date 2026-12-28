use super::*;

#[test]
fn promotion_gate_enforces_staleness_substitution_not_applicable_and_signatures() {
    let key = test_signing_key(11);
    let generation = test_gen_hex("candidate-gen");
    let wrong_gen = test_gen_hex("old-gen");
    let mut expected_revs = alloc::collections::BTreeMap::new();
    expected_revs.insert(alloc::string::String::from("Aspen"), alloc::string::String::from("ba34236e6"));

    let required = [
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideProvenanceClass::FreshPhysicalHost,
    ];

    // 1. Happy path: both required classes verified & fresh.
    let vm = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "britton-desktop",
        &generation,
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let phys = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "aspen1",
        &generation,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let trusted = [key.verifying_key()];
    let allow = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[vm.clone(), phys.clone()],
        1600,
        None,
        &trusted,
    );
    assert!(allow.allowed);
    assert_eq!(allow.decision, PromotionDecision::Allow);
    assert!(allow.missing_classes.is_empty());

    // 2. TTL expired by 1 second -> denied.
    let expired = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[vm.clone(), phys.clone()],
        1601,
        None,
        &trusted,
    );
    assert!(!expired.allowed);
    assert_eq!(expired.decision, PromotionDecision::Deny);
    assert_eq!(expired.missing_classes.len(), 2);
    assert!(expired.rejected_receipts.iter().all(|r| r.reason == ReceiptRejectionReason::TtlExpired));

    // 3. Generation mismatch -> denied.
    let stale_gen = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "aspen1",
        &wrong_gen,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let gen_deny = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[vm.clone(), stale_gen],
        1200,
        None,
        &trusted,
    );
    assert!(!gen_deny.allowed);
    assert_eq!(gen_deny.missing_classes, alloc::vec![RisingTideProvenanceClass::FreshPhysicalHost]);
    assert!(gen_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::GenerationMismatch));

    // 4. git_rev mismatch -> denied.
    let stale_rev = make_signed_receipt(
        &key,
        "Aspen",
        "000000000",
        "aspen1",
        &generation,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let rev_deny = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[vm.clone(), stale_rev],
        1200,
        None,
        &trusted,
    );
    assert!(!rev_deny.allowed);
    assert!(rev_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::GitRevMismatch));

    // 5. Substitution attempt: LoopbackUnit and CassetteReplay CANNOT satisfy FreshPhysicalHost.
    let unit = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "aspen1",
        &generation,
        RisingTideProvenanceClass::LoopbackUnit,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let cassette = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "aspen1",
        &generation,
        RisingTideProvenanceClass::CassetteReplay,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let sub_deny = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[vm.clone(), unit, cassette],
        1200,
        None,
        &trusted,
    );
    assert!(!sub_deny.allowed);
    assert_eq!(sub_deny.missing_classes, alloc::vec![RisingTideProvenanceClass::FreshPhysicalHost]);
    assert!(
        sub_deny
            .rejected_receipts
            .iter()
            .any(|r| r.reason == ReceiptRejectionReason::ProvenanceSubstitution)
    );

    // 6. NotApplicable and Failed NEVER pass promotion.
    let na_phys = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "britton-mac-pro",
        &generation,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::NotApplicable,
        1000,
        600,
    );
    let na_deny =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[vm.clone(), na_phys], 1200, None, &trusted);
    assert!(!na_deny.allowed);
    assert!(na_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::StatusNotVerified));

    let failed_phys = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "aspen1",
        &generation,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Failed,
        1000,
        600,
    );
    let failed_deny = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[vm.clone(), failed_phys],
        1200,
        None,
        &trusted,
    );
    assert!(!failed_deny.allowed);

    // 7. Tampered signature -> denied.
    let mut forged = phys.clone();
    forged.host = alloc::string::String::from("evil-host");
    let sig_deny =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[vm.clone(), forged], 1200, None, &trusted);
    assert!(!sig_deny.allowed);
    assert!(sig_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::InvalidSignature));

    // 8. Trusted pubkey pinning rejects receipts from untrusted signers and empty keysets.
    let other_key = test_signing_key(99);
    let untrusted_deny = evaluate_world_promotion_with_trusted_keys(
        &generation,
        &expected_revs,
        &required,
        &[vm.clone(), phys.clone()],
        1200,
        None,
        &[other_key.verifying_key()],
    );
    assert!(!untrusted_deny.allowed);
    assert!(untrusted_deny.rejected_receipts.iter().all(|r| r.reason == ReceiptRejectionReason::UntrustedSigner));

    let empty_keys_deny =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[vm.clone(), phys.clone()], 1200, None, &[]);
    assert!(!empty_keys_deny.allowed);
    assert!(empty_keys_deny.reasons.iter().any(|reason| reason.contains("trusted_pubkeys must be non-empty")));

    // 9. Empty required_classes or malformed candidate_gen fails closed.
    assert!(
        !evaluate_world_promotion(&generation, &expected_revs, &[], &[vm.clone(), phys.clone()], 1200, None, &trusted)
            .allowed
    );
    assert!(!evaluate_world_promotion("not-hex", &expected_revs, &required, &[vm, phys], 1200, None, &trusted).allowed);
}

#[test]
fn promotion_gate_newer_failed_receipt_supersedes_older_verified_receipt() {
    let key = test_signing_key(61);
    let generation = test_gen_hex("supersede-gen");
    let mut expected_revs = alloc::collections::BTreeMap::new();
    expected_revs.insert(alloc::string::String::from("Aspen"), alloc::string::String::from("ba34236e6"));
    let required = [RisingTideProvenanceClass::FreshPhysicalHost];

    let older_verified = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "aspen1",
        &generation,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let newer_failed = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "aspen1",
        &generation,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Failed,
        1100,
        600,
    );

    let trusted = [key.verifying_key()];
    // Same host: newer Failed supersedes older Verified -> Deny (regardless of input slice order).
    let deny_fwd = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[older_verified.clone(), newer_failed.clone()],
        1200,
        None,
        &trusted,
    );
    assert!(!deny_fwd.allowed);
    assert_eq!(deny_fwd.decision, PromotionDecision::Deny);
    assert_eq!(deny_fwd.missing_classes, alloc::vec![RisingTideProvenanceClass::FreshPhysicalHost]);

    let deny_rev = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[newer_failed.clone(), older_verified.clone()],
        1200,
        None,
        &trusted,
    );
    assert!(!deny_rev.allowed);
    assert_eq!(deny_rev.decision, PromotionDecision::Deny);

    // Cross-host active failure also blocks promotion even if another host passed.
    let other_host_failed = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "aspen2",
        &generation,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Failed,
        1100,
        600,
    );
    let deny_cross_host = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[older_verified.clone(), other_host_failed],
        1200,
        None,
        &trusted,
    );
    assert!(!deny_cross_host.allowed);
    assert_eq!(deny_cross_host.decision, PromotionDecision::Deny);

    // A still-newer Verified receipt on aspen1 supersedes the earlier Failed receipt -> Allow.
    let recovery_verified = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "aspen1",
        &generation,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Verified,
        1150,
        600,
    );
    let allow_recovered = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[older_verified.clone(), newer_failed.clone(), recovery_verified],
        1200,
        None,
        &trusted,
    );
    assert!(allow_recovered.allowed);
    assert_eq!(allow_recovered.decision, PromotionDecision::Allow);

    // A forged (invalid signature) newer Failed receipt must NOT supersede a valid Verified receipt.
    let mut forged_failed = newer_failed;
    forged_failed.signature_hex = alloc::string::String::from("0").repeat(128);
    let allow_ignores_forged = evaluate_world_promotion(
        &generation,
        &expected_revs,
        &required,
        &[older_verified, forged_failed],
        1200,
        None,
        &trusted,
    );
    assert!(allow_ignores_forged.allowed);
    assert!(
        allow_ignores_forged
            .rejected_receipts
            .iter()
            .any(|item| item.reason == ReceiptRejectionReason::InvalidSignature)
    );
}
