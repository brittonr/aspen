//! Unit tests verifying Kamacite `RisingTidePolicy` bitmask enforcement and provenance parity.
// r[verify molten.kamacite.vein_generated_nostd_domain_types]

#[test]
fn rising_tide_provenance_class_roundtrips_with_kamacite_closed_enum() {
    for class in crate::rising_tide::RisingTideProvenanceClass::ALL {
        let kamacite = crate::rising_tide::KamaciteRisingTideProvenanceClass::from(class);
        assert_eq!(kamacite.as_str(), class.as_str());
        assert_eq!(crate::rising_tide::RisingTideProvenanceClass::from(kamacite), class);
    }
}

#[test]
fn enforces_required_classes_and_fail_closed_guards() {
    let key = super::test_signing_key(7);
    let trusted = [key.verifying_key()];
    let candidate_gen = super::test_gen_hex("rising-tide-policy-gen");
    let mut expected_repos = alloc::collections::BTreeMap::new();
    expected_repos.insert(alloc::string::String::from("Aspen"), alloc::string::String::from("30ed0e463"));

    let required = [
        crate::rising_tide::RisingTideProvenanceClass::DeterministicChaosControlVm,
        crate::rising_tide::RisingTideProvenanceClass::FreshPhysicalHost,
    ];
    let policy = crate::rising_tide::rising_tide_policy_from_required_classes(&required);
    assert!(crate::rising_tide::rising_tide_policy_enforces_fail_closed_guards(policy));
    assert_eq!(crate::rising_tide::rising_tide_policy_required_classes(policy), required);

    let vm_receipt = super::make_signed_receipt(&key, super::SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "30ed0e463",
        host: "vm-1",
        generation: &candidate_gen,
        provenance_class: crate::rising_tide::RisingTideProvenanceClass::DeterministicChaosControlVm,
        status: crate::rising_tide::RisingTideStatus::Verified,
        recorded_at_unix_secs: 1_000,
        ttl_secs: 3_600,
    });
    let host_receipt = super::make_signed_receipt(&key, super::SignedReceiptSpec {
        repo: "Aspen",
        git_rev: "30ed0e463",
        host: "host-1",
        generation: &candidate_gen,
        provenance_class: crate::rising_tide::RisingTideProvenanceClass::FreshPhysicalHost,
        status: crate::rising_tide::RisingTideStatus::Verified,
        recorded_at_unix_secs: 1_000,
        ttl_secs: 3_600,
    });
    let receipts = [vm_receipt, host_receipt];

    let allowed =
        crate::rising_tide::evaluate_world_promotion_with_policy(policy, crate::rising_tide::PromotionEvalInput {
            candidate_gen: &candidate_gen,
            expected_repo_revs: &expected_repos,
            required_classes: &[],
            receipts: &receipts,
            now_unix_secs: 1_500,
            hardware_break_glass: None,
            trusted_pubkeys: &trusted,
        });
    assert!(allowed.allowed, "valid Kamacite RisingTidePolicy must allow promotion: {:?}", allowed.reasons);

    // Clearing DENY_CLASS_SUBSTITUTION must fail closed even when receipts are present.
    let weakened = crate::rising_tide::RisingTidePolicy::from_bits(
        policy.bits() & !crate::rising_tide::RisingTidePolicy::DENY_CLASS_SUBSTITUTION,
    )
    .expect("subset bits valid");
    let denied =
        crate::rising_tide::evaluate_world_promotion_with_policy(weakened, crate::rising_tide::PromotionEvalInput {
            candidate_gen: &candidate_gen,
            expected_repo_revs: &expected_repos,
            required_classes: &[],
            receipts: &receipts,
            now_unix_secs: 1_500,
            hardware_break_glass: None,
            trusted_pubkeys: &trusted,
        });
    assert!(!denied.allowed, "weakened RisingTidePolicy missing guard bits must fail closed");
    assert_eq!(denied.decision, crate::rising_tide::PromotionDecision::Deny);
    assert!(crate::rising_tide::RisingTidePolicy::from_bits(1u32 << 8).is_err());
}
