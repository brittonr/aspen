use super::*;

fn test_signing_key(seed_byte: u8) -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[seed_byte; 32])
}

fn test_gen_hex(label: &str) -> alloc::string::String {
    alloc::string::String::from(blake3::hash(label.as_bytes()).to_hex().as_str())
}

fn make_signed_receipt(
    key: &ed25519_dalek::SigningKey,
    repo: &str,
    git_rev: &str,
    host: &str,
    generation: &str,
    provenance_class: RisingTideProvenanceClass,
    status: RisingTideStatus,
    recorded_at_unix_secs: u64,
    ttl_secs: u64,
) -> RisingTideReceipt {
    let mut receipt = RisingTideReceipt {
        schema: alloc::string::String::from(RISING_TIDE_RECEIPT_SCHEMA),
        repo: alloc::string::String::from(repo),
        git_rev: alloc::string::String::from(git_rev),
        host: alloc::string::String::from(host),
        arch: alloc::string::String::from("x86_64-linux"),
        generation_blake3: alloc::string::String::from(generation),
        provenance_class,
        status,
        profile: Some(alloc::string::String::from("aspen-rising-tide-v1")),
        replay_digest_blake3: Some(test_gen_hex("replay-digest")),
        guest_image_closure_digest: Some(test_gen_hex("guest-closure")),
        non_claims: alloc::vec![alloc::string::String::from("does not claim WAN multi-region failover")],
        recorded_at_unix_secs,
        fabric_logical_tick: 42,
        ttl_secs,
        signer_key_id: alloc::string::String::new(),
        signature_hex: alloc::string::String::new(),
    };
    receipt.sign_with_key(key).expect("sign valid receipt");
    receipt
}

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
fn receipt_sign_verify_and_tamper_detection() {
    let key = test_signing_key(7);
    let generation = test_gen_hex("gen-1");
    let receipt = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "britton-desktop",
        &generation,
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideStatus::Verified,
        1_700_000_000,
        3600,
    );

    let verified_key = receipt.verify_signature().expect("valid signature verifies");
    assert_eq!(verified_key.to_bytes(), key.verifying_key().to_bytes());
    receipt.verify_signature_with_key(&key.verifying_key()).expect("explicit verifying key matches");

    let other_key = test_signing_key(9);
    assert!(matches!(
        receipt.verify_signature_with_key(&other_key.verifying_key()),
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
    assert!(matches!(tampered_rev.verify_signature(), Err(RisingTideError::InvalidSignature(_))));
    assert_ne!(tampered_rev.receipt_blake3(), original_id);

    // Tamper with status -> signature verification fails.
    let mut tampered_status = receipt.clone();
    tampered_status.status = RisingTideStatus::Failed;
    assert!(matches!(tampered_status.verify_signature(), Err(RisingTideError::InvalidSignature(_))));

    // Tamper with non_claims -> signature verification fails.
    let mut tampered_nc = receipt.clone();
    tampered_nc.non_claims.push(alloc::string::String::from("extra"));
    assert!(matches!(tampered_nc.verify_signature(), Err(RisingTideError::InvalidSignature(_))));

    // Uppercase hex digest rejected.
    let mut bad_hex = receipt.clone();
    bad_hex.generation_blake3 = generation.to_ascii_uppercase();
    assert!(matches!(bad_hex.validate_fields(), Err(RisingTideError::InvalidHexDigest { .. })));

    // Empty non_claims fails even before signing.
    let mut empty_nc = receipt;
    empty_nc.non_claims.clear();
    assert!(matches!(empty_nc.sign_with_key(&key), Err(RisingTideError::EmptyNonClaims)));
}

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
fn hardware_break_glass_requires_valid_signature_non_claims_and_approver_kind() {
    let bg_key = test_signing_key(21);
    let trusted = [bg_key.verifying_key()];
    let generation = test_gen_hex("emergency-gen");
    let expected_revs = alloc::collections::BTreeMap::new();
    let required = [RisingTideProvenanceClass::CrossHostLive];

    // Valid break-glass with iphone-secure-enclave-faceid passes.
    let mut valid_bg = HardwareBreakGlass {
        schema: alloc::string::String::from(RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: generation.clone(),
        approver_kind: alloc::string::String::from("iphone-secure-enclave-faceid"),
        reason: alloc::string::String::from("emergency security patch during peer maintenance"),
        non_claims: alloc::vec![alloc::string::String::from("cross-host live quorum not yet re-run")],
        issued_at_unix_secs: 1000,
        expires_at_unix_secs: 2000,
        signer_key_id: alloc::string::String::new(),
        signature_hex: alloc::string::String::new(),
    };
    valid_bg.sign_with_key(&bg_key).expect("sign break-glass");

    // Self-signed break-glass with empty or mismatched trusted_pubkeys MUST fail closed!
    assert!(matches!(valid_bg.verify(&generation, 1500, &[]), Err(RisingTideError::EmptyTrustedKeyset)));
    let attacker_key = test_signing_key(77);
    let mut self_signed_bg = valid_bg.clone();
    self_signed_bg.sign_with_key(&attacker_key).expect("sign attacker break-glass");
    assert!(matches!(
        self_signed_bg.verify(&generation, 1500, &trusted),
        Err(RisingTideError::UntrustedSigner(_))
    ));
    let deny_empty_bg =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(valid_bg.clone()), &[]);
    assert!(!deny_empty_bg.allowed);
    let deny_untrusted_bg =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(self_signed_bg), &trusted);
    assert!(!deny_untrusted_bg.allowed);

    let allowed =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(valid_bg.clone()), &trusted);
    assert!(allowed.allowed);
    assert_eq!(allowed.decision, PromotionDecision::AllowWithBreakGlass);
    assert!(allowed.break_glass_used);
    assert_eq!(allowed.break_glass_approver_kind.as_deref(), Some("iphone-secure-enclave-faceid"));

    // Valid break-glass with yubikey-piv also passes.
    let mut yubikey_bg = valid_bg.clone();
    yubikey_bg.approver_kind = alloc::string::String::from("yubikey-piv");
    yubikey_bg.sign_with_key(&bg_key).expect("sign yubikey break-glass");
    let allowed_yk =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(yubikey_bg), &trusted);
    assert!(allowed_yk.allowed);
    assert_eq!(allowed_yk.break_glass_approver_kind.as_deref(), Some("yubikey-piv"));

    // Empty non_claims is rejected.
    let mut no_nc = valid_bg.clone();
    no_nc.non_claims.clear();
    let deny_no_nc = evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(no_nc), &trusted);
    assert!(!deny_no_nc.allowed);

    // Blank non_claims entry is rejected.
    let mut blank_nc = valid_bg.clone();
    blank_nc.non_claims = alloc::vec![alloc::string::String::from("   ")];
    let deny_blank_nc =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(blank_nc), &trusted);
    assert!(!deny_blank_nc.allowed);

    // Unapproved software approver_kind is rejected.
    let mut soft_bg = valid_bg.clone();
    soft_bg.approver_kind = alloc::string::String::from("software-ci-bot");
    let deny_soft =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(soft_bg), &trusted);
    assert!(!deny_soft.allowed);

    // Wrong candidate generation is rejected (anti-replay across generations).
    let other_gen = test_gen_hex("other-gen");
    let deny_replay =
        evaluate_world_promotion(&other_gen, &expected_revs, &required, &[], 1500, Some(valid_bg.clone()), &trusted);
    assert!(!deny_replay.allowed);

    // Expired break-glass is rejected.
    let deny_expired =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[], 2001, Some(valid_bg.clone()), &trusted);
    assert!(!deny_expired.allowed);

    // Tampered signature is rejected.
    let mut bad_sig = valid_bg;
    bad_sig.reason = alloc::string::String::from("tampered reason");
    let deny_sig = evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(bad_sig), &trusted);
    assert!(!deny_sig.allowed);
}

#[test]
fn schedule_evaluation_honestly_skips_kvm_on_non_kvm_hosts_and_claims_with_fence() {
    let schedules = alloc::vec![
        RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("chaos-vm-hourly"),
            profile: alloc::string::String::from("chaoscontrol-vm-tier1"),
            required_verify_kvm: true,
            required_arch: Some(alloc::string::String::from("x86_64-linux")),
            interval_secs: 3600,
            generation_fence: 1,
            next_due_unix_secs: 1000,
            last_claimed_by: None,
            last_receipt_blake3: None,
        },
        RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("cross-host-live"),
            profile: alloc::string::String::from("aspen-mesh-live"),
            required_verify_kvm: false,
            required_arch: None,
            interval_secs: 1800,
            generation_fence: 1,
            next_due_unix_secs: 1000,
            last_claimed_by: None,
            last_receipt_blake3: None,
        },
        RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("future-check"),
            profile: alloc::string::String::from("future"),
            required_verify_kvm: false,
            required_arch: None,
            interval_secs: 600,
            generation_fence: 1,
            next_due_unix_secs: 2000,
            last_claimed_by: None,
            last_receipt_blake3: None,
        },
    ];

    // Non-KVM macOS/aarch64 host honestly skips KVM schedule and only claims non-KVM due work.
    let mac_host = HostCapabilityProfile {
        host: alloc::string::String::from("britton-mac-pro"),
        arch: alloc::string::String::from("aarch64-darwin"),
        verify_kvm: false,
        dev_kvm_present: false,
        lan_ip: Some(alloc::string::String::from("192.168.1.50")),
        generation_blake3: None,
    };
    let mac_eval = evaluate_due_schedules(&schedules, &mac_host, 1200);
    assert_eq!(mac_eval.due.len(), 1);
    assert_eq!(mac_eval.due[0].schedule_id, "cross-host-live");
    assert_eq!(mac_eval.skipped.len(), 2);
    assert_eq!(mac_eval.skipped[0].schedule_id, "chaos-vm-hourly");
    assert_eq!(mac_eval.skipped[0].reason, ScheduleSkipReason::VerifyKvmDisabled);
    assert_eq!(mac_eval.skipped[1].schedule_id, "future-check");
    assert_eq!(mac_eval.skipped[1].reason, ScheduleSkipReason::NotYetDue);

    // KVM-enabled x86_64 host without /dev/kvm skips KVM honestly with DevKvmAbsent.
    let no_dev_kvm = HostCapabilityProfile {
        host: alloc::string::String::from("aspen-no-dev"),
        arch: alloc::string::String::from("x86_64-linux"),
        verify_kvm: true,
        dev_kvm_present: false,
        lan_ip: None,
        generation_blake3: None,
    };
    let no_dev_eval = evaluate_due_schedules(&schedules, &no_dev_kvm, 1200);
    assert!(
        no_dev_eval
            .skipped
            .iter()
            .any(|s| s.schedule_id == "chaos-vm-hourly" && s.reason == ScheduleSkipReason::DevKvmAbsent)
    );

    // Full KVM x86_64 host gets both due schedules and bumps generation_fence on claim.
    let kvm_host = HostCapabilityProfile {
        host: alloc::string::String::from("britton-desktop"),
        arch: alloc::string::String::from("x86_64-linux"),
        verify_kvm: true,
        dev_kvm_present: true,
        lan_ip: Some(alloc::string::String::from("192.168.1.10")),
        generation_blake3: Some(test_gen_hex("desktop-gen")),
    };
    let kvm_eval = evaluate_due_schedules(&schedules, &kvm_host, 1200);
    assert_eq!(kvm_eval.due.len(), 2);
    let claimed = claim_schedule_window(&kvm_eval.due[0], &kvm_host, 1200).expect("claim due schedule");
    assert_eq!(claimed.generation_fence, 2);
    assert_eq!(claimed.next_due_unix_secs, 1200 + 3600);
    assert_eq!(claimed.last_claimed_by.as_deref(), Some("britton-desktop"));

    // Re-claiming the same window immediately fails because next_due_unix_secs advanced.
    assert!(matches!(
        claim_schedule_window(&claimed, &kvm_host, 1200),
        Err(RisingTideError::ScheduleNotDue { .. })
    ));
}

#[test]
fn fleet_capability_matrix_projects_9_repos_by_6_columns_deterministically() {
    let key = test_signing_key(33);
    let gen_desktop = test_gen_hex("desktop-gen-v1");
    let gen_mac = test_gen_hex("mac-gen-v1");
    let gen_old = test_gen_hex("old-gen-v0");

    let mut expected_revs = alloc::collections::BTreeMap::new();
    expected_revs.insert(alloc::string::String::from("Aspen"), alloc::string::String::from("ba34236e6"));
    expected_revs.insert(alloc::string::String::from("Kiln"), alloc::string::String::from("111111111"));

    let mut expected_gens = alloc::collections::BTreeMap::new();
    expected_gens.insert(alloc::string::String::from("britton-desktop"), gen_desktop.clone());
    expected_gens.insert(alloc::string::String::from("britton-mac-pro"), gen_mac.clone());

    let aspen_vm = make_signed_receipt(
        &key,
        "Aspen",
        "ba34236e6",
        "britton-desktop",
        &gen_desktop,
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let kiln_stale = make_signed_receipt(
        &key,
        "Kiln",
        "000000000",
        "britton-desktop",
        &gen_old,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    let darwin_na = make_signed_receipt(
        &key,
        "Onix-Darwin",
        "darwin-rev",
        "britton-mac-pro",
        &gen_mac,
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideStatus::NotApplicable,
        1000,
        600,
    );
    let mantle_unit_only = make_signed_receipt(
        &key,
        "Mantle",
        "mantle-rev",
        "britton-desktop",
        &gen_desktop,
        RisingTideProvenanceClass::LoopbackUnit,
        RisingTideStatus::Verified,
        1000,
        600,
    );

    let trusted = [key.verifying_key()];
    let matrix = project_fleet_capability_matrix(
        &[aspen_vm.clone(), kiln_stale.clone(), darwin_na, mantle_unit_only],
        &expected_revs,
        &expected_gens,
        1200,
        &trusted,
    );

    // Empty trusted_pubkeys MUST fail closed and reject every self-signed receipt.
    let empty_matrix =
        project_fleet_capability_matrix(&[aspen_vm.clone(), kiln_stale], &expected_revs, &expected_gens, 1200, &[]);
    assert_eq!(empty_matrix.rejected_receipts.len(), 2);
    assert!(
        empty_matrix
            .rejected_receipts
            .iter()
            .all(|rejected| rejected.reason == ReceiptRejectionReason::UntrustedSigner)
    );
    let empty_aspen = empty_matrix.rows.iter().find(|r| r.repo == "Aspen").expect("Aspen row");
    assert_eq!(empty_aspen.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::NotRecorded);

    assert_eq!(matrix.rows.len(), 9);
    assert_eq!(matrix.columns.len(), 6);
    let repo_names: alloc::vec::Vec<&str> = matrix.rows.iter().map(|r| r.repo.as_str()).collect();
    assert_eq!(repo_names, RISING_TIDE_REPOS);
    for row in &matrix.rows {
        assert_eq!(row.cells.len(), 6);
    }

    let aspen = matrix.rows.iter().find(|r| r.repo == "Aspen").expect("Aspen row");
    assert_eq!(aspen.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::Verified);
    assert_eq!(aspen.cells[&MatrixColumn::DeterministicChaosControlVm].receipt_blake3_refs, alloc::vec![
        aspen_vm.receipt_blake3()
    ]);
    assert!(!aspen.cells[&MatrixColumn::DeterministicChaosControlVm].non_claims.is_empty());
    assert_eq!(aspen.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::Verified);

    let kiln = matrix.rows.iter().find(|r| r.repo == "Kiln").expect("Kiln row");
    assert_eq!(kiln.cells[&MatrixColumn::FreshPhysicalHost].state, MatrixCellState::Stale);
    assert_eq!(kiln.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::Stale);

    let darwin = matrix.rows.iter().find(|r| r.repo == "Onix-Darwin").expect("Onix-Darwin row");
    assert_eq!(darwin.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::NotApplicable);
    assert_eq!(darwin.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::NotApplicable);

    // Unit tests alone cannot mark WorldPromotion as Verified.
    let mantle = matrix.rows.iter().find(|r| r.repo == "Mantle").expect("Mantle row");
    assert_eq!(mantle.cells[&MatrixColumn::LoopbackUnit].state, MatrixCellState::Verified);
    assert_eq!(mantle.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::NotRecorded);

    let onixos = matrix.rows.iter().find(|r| r.repo == "OnixOS").expect("OnixOS row");
    assert_eq!(onixos.cells[&MatrixColumn::LoopbackUnit].state, MatrixCellState::NotRecorded);
}

#[test]
fn matrix_rejects_tampered_untrusted_and_handles_superseding_and_ttl() {
    let trusted_key = test_signing_key(41);
    let untrusted_key = test_signing_key(42);
    let gen_a = test_gen_hex("gen-a");

    let expected_revs = alloc::collections::BTreeMap::new();
    let expected_gens = alloc::collections::BTreeMap::new();

    // Tampered receipt must never verify a cell.
    let mut tampered = make_signed_receipt(
        &trusted_key,
        "Tile",
        "rev-1",
        "aspen1",
        &gen_a,
        RisingTideProvenanceClass::FreshPhysicalHost,
        RisingTideStatus::Verified,
        1000,
        600,
    );
    tampered.git_rev = alloc::string::String::from("rev-forged");

    // Untrusted receipt must be rejected when trusted_pubkeys is supplied.
    let untrusted = make_signed_receipt(
        &untrusted_key,
        "Noble",
        "rev-2",
        "aspen1",
        &gen_a,
        RisingTideProvenanceClass::CrossHostLive,
        RisingTideStatus::Verified,
        1000,
        600,
    );

    // Newer Verified supersedes older Failed on same host -> Verified.
    let old_fail = make_signed_receipt(
        &trusted_key,
        "ChaosControl",
        "rev-3",
        "britton-desktop",
        &gen_a,
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideStatus::Failed,
        900,
        600,
    );
    let new_pass = make_signed_receipt(
        &trusted_key,
        "ChaosControl",
        "rev-3",
        "britton-desktop",
        &gen_a,
        RisingTideProvenanceClass::DeterministicChaosControlVm,
        RisingTideStatus::Verified,
        1100,
        600,
    );

    // Expired TTL -> Stale.
    let expired = make_signed_receipt(
        &trusted_key,
        "Onix-Mesh",
        "rev-4",
        "aspen2",
        &gen_a,
        RisingTideProvenanceClass::CrossHostLive,
        RisingTideStatus::Verified,
        500,
        100,
    );

    let matrix = project_fleet_capability_matrix_with_trusted_keys(
        &[tampered, untrusted, old_fail, new_pass, expired],
        &expected_revs,
        &expected_gens,
        1200,
        &[trusted_key.verifying_key()],
    );

    assert_eq!(matrix.rejected_receipts.len(), 2);
    let tile = matrix.rows.iter().find(|r| r.repo == "Tile").expect("Tile row");
    assert_eq!(tile.cells[&MatrixColumn::FreshPhysicalHost].state, MatrixCellState::NotRecorded);

    let noble = matrix.rows.iter().find(|r| r.repo == "Noble").expect("Noble row");
    assert_eq!(noble.cells[&MatrixColumn::CrossHostLive].state, MatrixCellState::NotRecorded);

    let cc = matrix.rows.iter().find(|r| r.repo == "ChaosControl").expect("ChaosControl row");
    assert_eq!(cc.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::Verified);

    let mesh = matrix.rows.iter().find(|r| r.repo == "Onix-Mesh").expect("Onix-Mesh row");
    assert_eq!(mesh.cells[&MatrixColumn::CrossHostLive].state, MatrixCellState::Stale);
}

#[test]
fn schedule_evaluation_checks_arch_mismatch_and_invalid_interval() {
    let schedules = alloc::vec![
        RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("arm-only"),
            profile: alloc::string::String::from("darwin-check"),
            required_verify_kvm: false,
            required_arch: Some(alloc::string::String::from("aarch64-darwin")),
            interval_secs: 300,
            generation_fence: 1,
            next_due_unix_secs: 100,
            last_claimed_by: None,
            last_receipt_blake3: None,
        },
        RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("bad-zero-interval"),
            profile: alloc::string::String::from("broken"),
            required_verify_kvm: false,
            required_arch: None,
            interval_secs: 0,
            generation_fence: 1,
            next_due_unix_secs: 100,
            last_claimed_by: None,
            last_receipt_blake3: None,
        },
    ];

    let x86_host = HostCapabilityProfile {
        host: alloc::string::String::from("aspen1"),
        arch: alloc::string::String::from("x86_64-linux"),
        verify_kvm: true,
        dev_kvm_present: true,
        lan_ip: None,
        generation_blake3: None,
    };

    let eval = evaluate_due_schedules(&schedules, &x86_host, 500);
    assert!(eval.due.is_empty());
    assert_eq!(eval.skipped.len(), 2);
    assert_eq!(eval.skipped[0].schedule_id, "arm-only");
    assert_eq!(eval.skipped[0].reason, ScheduleSkipReason::ArchMismatch);
    assert_eq!(eval.skipped[1].schedule_id, "bad-zero-interval");
    assert_eq!(eval.skipped[1].reason, ScheduleSkipReason::InvalidSchedule);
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

#[test]
fn hardware_break_glass_rejects_future_dated_token() {
    let bg_key = test_signing_key(62);
    let trusted = [bg_key.verifying_key()];
    let generation = test_gen_hex("future-bg-gen");
    let expected_revs = alloc::collections::BTreeMap::new();
    let required = [RisingTideProvenanceClass::CrossHostLive];

    let mut future_bg = HardwareBreakGlass {
        schema: alloc::string::String::from(RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: generation.clone(),
        approver_kind: alloc::string::String::from("yubikey-piv"),
        reason: alloc::string::String::from("scheduled emergency window"),
        non_claims: alloc::vec![alloc::string::String::from("not yet valid")],
        issued_at_unix_secs: 2000,
        expires_at_unix_secs: 3000,
        signer_key_id: alloc::string::String::new(),
        signature_hex: alloc::string::String::new(),
    };
    future_bg.sign_with_key(&bg_key).expect("sign future break-glass");

    // now_unix_secs < issued_at_unix_secs -> rejected fail-closed.
    let deny_future =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1999, Some(future_bg.clone()), &trusted);
    assert!(!deny_future.allowed);
    assert_eq!(deny_future.decision, PromotionDecision::Deny);
    assert!(deny_future.reasons.iter().any(|reason| reason.contains("not yet valid")));

    // At exact issued_at_unix_secs -> allowed.
    let allow_at_issue =
        evaluate_world_promotion(&generation, &expected_revs, &required, &[], 2000, Some(future_bg), &trusted);
    assert!(allow_at_issue.allowed);
    assert_eq!(allow_at_issue.decision, PromotionDecision::AllowWithBreakGlass);
}

#[test]
fn rising_tide_schedule_bridges_cleanly_to_durable_schedule_v1_and_enforces_capabilities() {
    let receipt_digest = test_gen_hex("rt-last-receipt");
    let rt = RisingTideSchedule {
        schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
        schedule_id: alloc::string::String::from("rt-chaos-kvm"),
        profile: alloc::string::String::from("chaoscontrol-vm-matrix"),
        required_verify_kvm: true,
        required_arch: Some(alloc::string::String::from("x86_64")),
        interval_secs: 3600,
        generation_fence: 7,
        next_due_unix_secs: 10_000,
        last_claimed_by: Some(alloc::string::String::from("aspen2")),
        last_receipt_blake3: Some(receipt_digest.clone()),
    };

    // Zero lease TTL must be rejected fail-closed.
    assert!(matches!(
        rt.to_durable_schedule_v1(0, RisingTideCatchUpPolicy::RunLatestOnce, 3),
        Err(RisingTideError::InvalidSchedule(_))
    ));

    let durable = rt
        .to_durable_schedule_v1(600, RisingTideCatchUpPolicy::RunLatestOnce, 3)
        .expect("bridge to DurableScheduleV1");
    assert_eq!(durable.schema, RISING_TIDE_DURABLE_SCHEDULE_SCHEMA);
    assert_eq!(durable.fence_term, 3);
    assert_eq!(durable.fence_index, 7);
    assert!(durable.required_capabilities.contains("verify_kvm"));
    assert!(durable.required_capabilities.contains("arch:x86_64"));

    // Round-trip back to RisingTideSchedule is lossless.
    let roundtripped = RisingTideSchedule::from_durable_schedule_v1(&durable).expect("roundtrip back");
    assert_eq!(roundtripped, rt);

    // Host capability gating works through DurableScheduleV1::host_is_eligible.
    let non_kvm_host = HostCapabilityProfile {
        host: alloc::string::String::from("aspen3"),
        arch: alloc::string::String::from("x86_64"),
        verify_kvm: false,
        dev_kvm_present: false,
        lan_ip: None,
        generation_blake3: None,
    };
    assert_eq!(
        durable.host_is_eligible(&non_kvm_host, 10_000),
        Err(RisingTideError::ScheduleNotEligible {
            schedule_id: alloc::string::String::from("rt-chaos-kvm"),
            reason: ScheduleSkipReason::VerifyKvmDisabled,
        })
    );

    let kvm_host = HostCapabilityProfile {
        host: alloc::string::String::from("aspen2"),
        arch: alloc::string::String::from("x86_64"),
        verify_kvm: true,
        dev_kvm_present: true,
        lan_ip: None,
        generation_blake3: None,
    };
    assert!(durable.host_is_eligible(&kvm_host, 10_000).is_ok());
    assert!(matches!(durable.host_is_eligible(&kvm_host, 9_999), Err(RisingTideError::ScheduleNotDue { .. })));

    // B7: Unknown or misspelled capability strings MUST fail closed (never silently dropped).
    let mut unknown_cap = durable.clone();
    unknown_cap.required_capabilities.insert(alloc::string::String::from("gpu:h100"));
    assert!(matches!(
        RisingTideSchedule::from_durable_schedule_v1(&unknown_cap),
        Err(RisingTideError::InvalidSchedule(_))
    ));
    assert!(matches!(unknown_cap.host_is_eligible(&kvm_host, 10_000), Err(RisingTideError::InvalidSchedule(_))));

    let mut misspelled = durable;
    misspelled.required_capabilities.remove("verify_kvm");
    misspelled.required_capabilities.insert(alloc::string::String::from("verify-kvm"));
    assert!(matches!(misspelled.host_is_eligible(&kvm_host, 10_000), Err(RisingTideError::InvalidSchedule(_))));
}
