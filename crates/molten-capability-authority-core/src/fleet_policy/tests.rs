//! Unit tests for Kamacite `fleet_domain_types` authority policy and `SourceGateTrust` parity.
// r[verify molten.kamacite.vein_generated_nostd_domain_types]

#[test]
fn quorum_auth_policy_and_threshold_enforce_zero_trust_invariants() {
    assert_eq!(super::SCHEMA_BLAKE3, molten_core::fleet_domain_types::SCHEMA_BLAKE3);

    let full = super::QuorumAuthPolicy::from_bits(super::QuorumAuthPolicy::DEFINED_MASK).expect("defined mask valid");
    assert!(super::quorum_auth_policy_enforces_zero_trust(full));
    assert!(super::quorum_auth_policy_allows_offline_breakglass(full));

    let threshold = super::QuorumThreshold::new(2).expect("2-of-4 valid");
    assert!(super::validate_quorum_policy_and_threshold(full, threshold, 4).is_ok());
    assert!(super::validate_quorum_policy_and_threshold(full, threshold, 1).is_err());

    let missing_self_approval_deny = super::QuorumAuthPolicy::from_bits(
        super::REQUIRED_ZERO_TRUST_QUORUM_BITS & !super::QuorumAuthPolicy::DENY_SELF_APPROVAL,
    )
    .expect("subset mask valid");
    assert!(!super::quorum_auth_policy_enforces_zero_trust(missing_self_approval_deny));
    assert!(super::validate_quorum_policy_and_threshold(missing_self_approval_deny, threshold, 4).is_err());

    assert!(super::QuorumAuthPolicy::from_bits(1u32 << 6).is_err());
    assert!(super::QuorumThreshold::new(0).is_err());
    assert!(super::QuorumThreshold::new(17).is_err());
}

#[test]
fn source_gate_trust_claims_roundtrip_parity_with_kamacite_record() {
    assert_eq!(super::SourceGateTrust::SCHEMA_VERSION, crate::noble_admit_core::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA);
    let bin_hex =
        molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(&"1".repeat(64)).expect("valid bin hex");
    let pins_hex =
        molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(&"2".repeat(64)).expect("valid pins hex");
    let claims = crate::noble_admit_core::SourceGateTrustClaims {
        host: alloc::string::String::from("aspen1"),
        molten_bin_path: alloc::string::String::from("/nix/store/aaa-molten/bin/molten"),
        molten_bin_blake3: bin_hex,
        fleet_tcb_ca_dir: alloc::string::String::from("/etc/onixos/fleet-tcb-ca-path"),
        fleet_tcb_pins_blake3: pins_hex,
        claimed_signer_pubkey: [0xab; 32],
        signature: alloc::vec![0x01; 64],
    };
    let policy = super::QuorumAuthPolicy::from_bits(super::REQUIRED_ZERO_TRUST_QUORUM_BITS)
        .expect("zero-trust quorum bits valid");
    let record = super::source_gate_trust_from_claims(&claims, policy, alloc::vec![alloc::string::String::from(
        "claimed_signer_pubkey is untrusted hint only"
    )])
    .expect("project SourceGateTrust");
    assert!(super::source_gate_trust_matches_claims(&record, &claims));

    let mut drifted = record.clone();
    drifted.host = alloc::string::String::from("other-host");
    assert!(!super::source_gate_trust_matches_claims(&drifted, &claims));
}

#[test]
fn fleet_tcb_pins_enforces_strict_rescue_and_seal_bitmasks() {
    let digest = super::Blake3Hex::new("f".repeat(64)).expect("valid digest");
    let rescue = super::RescueGuardPolicy::from_bits(super::REQUIRED_STRICT_RESCUE_BITS).expect("strict rescue valid");
    let seal = super::MantleSealPolicy::from_bits(super::REQUIRED_STRICT_SEAL_BITS).expect("strict seal valid");
    let pins = super::FleetTcbPins {
        schema: alloc::string::String::from(super::FleetTcbPins::SCHEMA_VERSION),
        bundle_blake3: digest.clone(),
        meaning_closure_blake3: digest.clone(),
        lms_root_pin: digest,
        rescue_guard_policy: rescue,
        mantle_seal_policy: seal,
        non_claims: alloc::vec![alloc::string::String::from("offline root pin")],
    };
    assert!(super::validate_fleet_tcb_pins(&pins).is_ok());

    let mut weak_rescue = pins.clone();
    weak_rescue.rescue_guard_policy = super::RescueGuardPolicy::empty();
    assert!(super::validate_fleet_tcb_pins(&weak_rescue).is_err());

    let mut weak_seal = pins.clone();
    weak_seal.mantle_seal_policy = super::MantleSealPolicy::empty();
    assert!(super::validate_fleet_tcb_pins(&weak_seal).is_err());

    let mut bad_schema = pins;
    bad_schema.schema = alloc::string::String::from("wrong.schema.v0");
    assert!(super::validate_fleet_tcb_pins(&bad_schema).is_err());
}
