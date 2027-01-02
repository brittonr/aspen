use super::*;

fn aspen_rev_map() -> alloc::collections::BTreeMap<alloc::string::String, alloc::string::String> {
    alloc::collections::BTreeMap::from([(
        alloc::string::String::from("Aspen"),
        alloc::string::String::from("ba34236e6"),
    )])
}

fn eval_aspen(
    candidate_gen: &str,
    required_classes: &[RisingTideProvenanceClass],
    receipts: &[RisingTideReceipt],
    now_unix_secs: u64,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> RisingTidePromotionVerdict {
    evaluate_world_promotion(PromotionEvalInput {
        candidate_gen,
        expected_repo_revs: &aspen_rev_map(),
        required_classes,
        receipts,
        now_unix_secs,
        hardware_break_glass: None,
        trusted_pubkeys,
    })
}

fn assert_staleness_and_substitution_denials(
    key: &ed25519_dalek::SigningKey,
    generation: &str,
    vm: &RisingTideReceipt,
) {
    let trusted = [key.verifying_key()];
    let required = [
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideProvenanceClass::FreshPhysicalHost,
    ];
    let wrong_gen = test_gen_hex("old-gen");
    let stale_gen = make_signed_receipt(key, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "ba34236e6",
        host: "aspen1",
        generation: &wrong_gen,
        provenance_class: RisingTideProvenanceClass::FreshPhysicalHost,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1000,
        ttl_secs: 600,
    });
    let gen_deny = eval_aspen(generation, &required, &[vm.clone(), stale_gen], 1200, &trusted);
    assert!(!gen_deny.allowed);
    assert_eq!(gen_deny.missing_classes, alloc::vec![RisingTideProvenanceClass::FreshPhysicalHost]);
    assert!(gen_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::GenerationMismatch));

    let stale_rev = make_signed_receipt(key, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "000000000",
        host: "aspen1",
        generation,
        provenance_class: RisingTideProvenanceClass::FreshPhysicalHost,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1000,
        ttl_secs: 600,
    });
    let rev_deny = eval_aspen(generation, &required, &[vm.clone(), stale_rev], 1200, &trusted);
    assert!(!rev_deny.allowed);
    assert!(rev_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::GitRevMismatch));

    let unit = make_signed_receipt(key, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "ba34236e6",
        host: "aspen1",
        generation,
        provenance_class: RisingTideProvenanceClass::LoopbackUnit,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1000,
        ttl_secs: 600,
    });
    let cassette = make_signed_receipt(key, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "ba34236e6",
        host: "aspen1",
        generation,
        provenance_class: RisingTideProvenanceClass::CassetteReplay,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1000,
        ttl_secs: 600,
    });
    let sub_deny = eval_aspen(generation, &required, &[vm.clone(), unit, cassette], 1200, &trusted);
    assert!(!sub_deny.allowed);
    assert_eq!(sub_deny.missing_classes, alloc::vec![RisingTideProvenanceClass::FreshPhysicalHost]);
    assert!(
        sub_deny
            .rejected_receipts
            .iter()
            .any(|r| r.reason == ReceiptRejectionReason::ProvenanceSubstitution)
    );
}

fn assert_status_and_trust_denials(
    key: &ed25519_dalek::SigningKey,
    generation: &str,
    vm: &RisingTideReceipt,
    phys: &RisingTideReceipt,
) {
    let trusted = [key.verifying_key()];
    let required = [
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideProvenanceClass::FreshPhysicalHost,
    ];
    let na_phys = make_signed_receipt(key, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "ba34236e6",
        host: "britton-mac-pro",
        generation,
        provenance_class: RisingTideProvenanceClass::FreshPhysicalHost,
        status: RisingTideStatus::NotApplicable,
        recorded_at_unix_secs: 1000,
        ttl_secs: 600,
    });
    let na_deny = eval_aspen(generation, &required, &[vm.clone(), na_phys], 1200, &trusted);
    assert!(!na_deny.allowed);
    assert!(na_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::StatusNotVerified));

    let failed_phys = make_signed_receipt(key, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "ba34236e6",
        host: "aspen1",
        generation,
        provenance_class: RisingTideProvenanceClass::FreshPhysicalHost,
        status: RisingTideStatus::Failed,
        recorded_at_unix_secs: 1000,
        ttl_secs: 600,
    });
    assert!(!eval_aspen(generation, &required, &[vm.clone(), failed_phys], 1200, &trusted).allowed);

    let mut forged = phys.clone();
    forged.host = alloc::string::String::from("evil-host");
    let sig_deny = eval_aspen(generation, &required, &[vm.clone(), forged], 1200, &trusted);
    assert!(!sig_deny.allowed);
    assert!(sig_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::InvalidSignature));

    let other_key = test_signing_key(99);
    let other_keys = [other_key.verifying_key()];
    let expected_revs = aspen_rev_map();
    let sample_receipts = [vm.clone(), phys.clone()];
    let untrusted_deny = evaluate_world_promotion_with_trusted_keys(PromotionEvalInput {
        candidate_gen: generation,
        expected_repo_revs: &expected_revs,
        required_classes: &required,
        receipts: &sample_receipts,
        now_unix_secs: 1200,
        hardware_break_glass: None,
        trusted_pubkeys: &other_keys,
    });
    assert!(!untrusted_deny.allowed);
    assert!(untrusted_deny.rejected_receipts.iter().all(|r| r.reason == ReceiptRejectionReason::UntrustedSigner));

    let empty_keys_deny = eval_aspen(generation, &required, &[vm.clone(), phys.clone()], 1200, &[]);
    assert!(!empty_keys_deny.allowed);
    assert!(empty_keys_deny.reasons.iter().any(|reason| reason.contains("trusted_pubkeys must be non-empty")));
    assert!(!eval_aspen(generation, &[], &[vm.clone(), phys.clone()], 1200, &trusted).allowed);
    assert!(!eval_aspen("not-hex", &required, &[vm.clone(), phys.clone()], 1200, &trusted).allowed);
}

#[test]
fn gate_enforces_staleness_substitution_not_applicable_and_signatures() {
    let key = test_signing_key(11);
    let generation = test_gen_hex("candidate-gen");
    let trusted = [key.verifying_key()];
    let required = [
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideProvenanceClass::FreshPhysicalHost,
    ];
    let vm = make_signed_receipt(&key, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "ba34236e6",
        host: "britton-desktop",
        generation: &generation,
        provenance_class: RisingTideProvenanceClass::DeterministicChaosControlVm,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1000,
        ttl_secs: 600,
    });
    let phys = make_signed_receipt(&key, SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "ba34236e6",
        host: "aspen1",
        generation: &generation,
        provenance_class: RisingTideProvenanceClass::FreshPhysicalHost,
        status: RisingTideStatus::Verified,
        recorded_at_unix_secs: 1000,
        ttl_secs: 600,
    });

    let allow = eval_aspen(&generation, &required, &[vm.clone(), phys.clone()], 1600, &trusted);
    assert!(allow.allowed);
    assert_eq!(allow.decision, PromotionDecision::Allow);
    assert!(allow.missing_classes.is_empty());

    let expired = eval_aspen(&generation, &required, &[vm.clone(), phys.clone()], 1601, &trusted);
    assert!(!expired.allowed);
    assert_eq!(expired.decision, PromotionDecision::Deny);
    assert_eq!(expired.missing_classes.len(), 2);
    assert!(expired.rejected_receipts.iter().all(|r| r.reason == ReceiptRejectionReason::TtlExpired));

    assert_staleness_and_substitution_denials(&key, &generation, &vm);
    assert_status_and_trust_denials(&key, &generation, &vm, &phys);
}

#[test]
fn gate_newer_failed_receipt_supersedes_older_verified_receipt() {
    let key = test_signing_key(61);
    let generation = test_gen_hex("supersede-gen");
    let trusted = [key.verifying_key()];
    let required = [RisingTideProvenanceClass::FreshPhysicalHost];
    let mk = |host: &str, status: RisingTideStatus, ts: u64| {
        make_signed_receipt(&key, SignedReceiptSpec {
            repo: "Aspen",
            git_rev: "ba34236e6",
            host,
            generation: &generation,
            provenance_class: RisingTideProvenanceClass::FreshPhysicalHost,
            status,
            recorded_at_unix_secs: ts,
            ttl_secs: 600,
        })
    };
    let older_verified = mk("aspen1", RisingTideStatus::Verified, 1000);
    let newer_failed = mk("aspen1", RisingTideStatus::Failed, 1100);

    let deny_fwd = eval_aspen(&generation, &required, &[older_verified.clone(), newer_failed.clone()], 1200, &trusted);
    assert!(!deny_fwd.allowed);
    assert_eq!(deny_fwd.decision, PromotionDecision::Deny);
    assert_eq!(deny_fwd.missing_classes, alloc::vec![RisingTideProvenanceClass::FreshPhysicalHost]);

    let deny_rev = eval_aspen(&generation, &required, &[newer_failed.clone(), older_verified.clone()], 1200, &trusted);
    assert!(!deny_rev.allowed);
    assert_eq!(deny_rev.decision, PromotionDecision::Deny);

    let other_host_failed = mk("aspen2", RisingTideStatus::Failed, 1100);
    let deny_cross = eval_aspen(&generation, &required, &[older_verified.clone(), other_host_failed], 1200, &trusted);
    assert!(!deny_cross.allowed);
    assert_eq!(deny_cross.decision, PromotionDecision::Deny);

    let recovery = mk("aspen1", RisingTideStatus::Verified, 1150);
    let allow_rec =
        eval_aspen(&generation, &required, &[older_verified.clone(), newer_failed.clone(), recovery], 1200, &trusted);
    assert!(allow_rec.allowed);
    assert_eq!(allow_rec.decision, PromotionDecision::Allow);

    let mut forged_failed = newer_failed;
    forged_failed.signature_hex = alloc::string::String::from("0").repeat(128);
    let allow_forged = eval_aspen(&generation, &required, &[older_verified, forged_failed], 1200, &trusted);
    assert!(allow_forged.allowed);
    assert!(
        allow_forged
            .rejected_receipts
            .iter()
            .any(|item| item.reason == ReceiptRejectionReason::InvalidSignature)
    );
}
