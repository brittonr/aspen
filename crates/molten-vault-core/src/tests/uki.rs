//! UKI attestation policy unit tests.

#[test]
fn attestation_policy_enforces_approved_hashes_and_backwards_compat() {
    let uki_a = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let uki_b = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let uki_rogue = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

    // Default empty policy is backwards-compatible (does not require UKI).
    let default_policy = crate::ApprovedUkiPolicy::default();
    assert_eq!(default_policy.verify("aspen2", None), Ok(crate::UkiAttestationOutcome::NotRequired));

    // Per-machine allowlist (require_uki_attestation == false): aspen2 enforced, aspen3 unconstrained.
    let mut policy = crate::ApprovedUkiPolicy::new(crate::AttestationEnforcement::Permissive);
    policy
        .approve_machine_uki("aspen2", crate::ApprovedUkiHash::parse(uki_a).expect("valid hash"))
        .expect("approve a");
    policy
        .approve_machine_uki("aspen2", crate::ApprovedUkiHash::parse(uki_b).expect("valid hash"))
        .expect("approve b");
    policy.validate().expect("validate policy");

    assert_eq!(
        policy.verify("aspen2", Some(uki_a)),
        Ok(crate::UkiAttestationOutcome::Verified {
            measured_uki_blake3: crate::ApprovedUkiHash::parse(uki_a).expect("hash"),
        })
    );
    assert_eq!(
        policy.verify("aspen2", Some(uki_b)),
        Ok(crate::UkiAttestationOutcome::Verified {
            measured_uki_blake3: crate::ApprovedUkiHash::parse(uki_b).expect("hash"),
        })
    );
    assert_eq!(policy.verify("aspen3", None), Ok(crate::UkiAttestationOutcome::NotRequired));

    // Missing, malformed, or unapproved hash denied fail-closed.
    assert!(matches!(policy.verify("aspen2", None), Err(crate::UkiAttestationDenial::MissingMeasurement { .. })));
    assert!(matches!(
        policy.verify("aspen2", Some("not-a-blake3-hash")),
        Err(crate::UkiAttestationDenial::MalformedDigest { .. })
    ));
    assert!(matches!(
        policy.verify("aspen2", Some(&uki_a.to_ascii_uppercase())),
        Err(crate::UkiAttestationDenial::MalformedDigest { .. })
    ));
    assert!(matches!(
        policy.verify("aspen2", Some(uki_rogue)),
        Err(crate::UkiAttestationDenial::UnapprovedUkiHash { .. })
    ));

    // Global require_uki_attestation == true denies machines without configured hashes.
    let mut strict_policy = policy.clone();
    strict_policy.require_uki_attestation = true;
    assert!(matches!(
        strict_policy.verify("aspen3", None),
        Err(crate::UkiAttestationDenial::MissingMeasurement { .. })
    ));
    assert!(matches!(
        strict_policy.verify("aspen3", Some(uki_a)),
        Err(crate::UkiAttestationDenial::NoApprovedUkiForMachine { .. })
    ));

    // JSON serialization roundtrip + deny_unknown_fields.
    let json = serde_json::to_string(&strict_policy).expect("serialize policy");
    let decoded: crate::ApprovedUkiPolicy = serde_json::from_str(&json).expect("deserialize policy");
    assert_eq!(decoded, strict_policy);
    assert!(serde_json::from_str::<crate::ApprovedUkiPolicy>(r#"{"require_uki_attestation":true,"extra":1}"#).is_err());
}
