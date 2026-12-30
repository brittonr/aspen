//! Unit tests verifying `#![no_std]` Kamacite `fleet_domain_types` schema pin and wire invariants.
// r[verify molten.kamacite.vein_generated_nostd_domain_types]

#[test]
fn kamacite_fleet_domain_schema_blake3_matches_pin() {
    assert_eq!(super::SCHEMA_BLAKE3, super::PINNED_FLEET_DOMAIN_SCHEMA_BLAKE3);
    assert!(super::matches_kamacite_schema_blake3(super::PINNED_FLEET_DOMAIN_SCHEMA_BLAKE3));
    assert!(super::verify_fleet_domain_schema_blake3(super::PINNED_FLEET_DOMAIN_SCHEMA_BLAKE3).is_ok());

    let tampered = "0000000000000000000000000000000000000000000000000000000000000000";
    assert!(!super::matches_kamacite_schema_blake3(tampered));
    assert!(super::verify_fleet_domain_schema_blake3(tampered).is_err());
    assert!(super::verify_fleet_domain_schema_blake3("short").is_err());
}

#[test]
fn strict_policy_bitmasks_reject_reserved_bits_and_roundtrip_wire_bytes() {
    let quorum = super::strict_quorum_auth_policy();
    assert_eq!(quorum.bits(), super::QuorumAuthPolicy::DEFINED_MASK);
    assert_eq!(super::QuorumAuthPolicy::from_wire_bytes(quorum.to_wire_bytes()), Ok(quorum));
    assert!(super::QuorumAuthPolicy::from_bits(1u32 << 6).is_err());

    let rising = super::strict_rising_tide_policy();
    assert_eq!(rising.bits(), super::RisingTidePolicy::DEFINED_MASK);
    assert_eq!(super::RisingTidePolicy::from_wire_bytes(rising.to_wire_bytes()), Ok(rising));
    assert!(super::RisingTidePolicy::from_bits(1u32 << 8).is_err());

    let seal = super::strict_mantle_seal_policy();
    assert_eq!(seal.bits(), super::MantleSealPolicy::DEFINED_MASK);
    assert_eq!(super::MantleSealPolicy::from_wire_bytes(seal.to_wire_bytes()), Ok(seal));
    assert!(super::MantleSealPolicy::from_bits(1u32 << 6).is_err());

    let rescue = super::strict_rescue_guard_policy();
    assert_eq!(rescue.bits(), super::RescueGuardPolicy::DEFINED_MASK);
    assert_eq!(super::RescueGuardPolicy::from_wire_bytes(rescue.to_wire_bytes()), Ok(rescue));
    assert!(super::RescueGuardPolicy::from_bits(1u64 << 6).is_err());
}

#[test]
fn kamacite_domain_record_types_and_bounds_enforce_invariants() {
    let hex = super::Blake3Hex::new("a".repeat(64)).expect("valid lowercase 64-hex");
    assert!(super::Blake3Hex::new("A".repeat(64)).is_err());
    assert!(super::B3Digest::new(alloc::format!("b3:{}", hex.as_str())).is_ok());
    assert!(super::B3Digest::new(alloc::format!("b3:b3:{}", hex.as_str())).is_err());

    let lease = super::MantleGcLease {
        schema: alloc::string::String::from(super::MantleGcLease::SCHEMA_VERSION),
        lease_id: alloc::string::String::from("lease-1"),
        host: alloc::string::String::from("aspen1"),
        pinned_store_paths: alloc::vec![alloc::string::String::from("/nix/store/aaa")],
        created_at_ms: 100,
        expires_at_ms: 200,
    };
    assert_eq!(lease.schema, "aspen.mantle.gc-lease.v1");

    let replay = super::FlakeReplayRecord {
        replay_id: alloc::string::String::from("replay-1"),
        schema: alloc::string::String::from(super::FlakeReplayRecord::SCHEMA_VERSION),
        host: alloc::string::String::from("aspen1"),
        repo: alloc::string::String::from("OnixResearch/aspen"),
        rev: alloc::string::String::from("30ed0e463"),
        target: alloc::string::String::from(".#checks.x86_64-linux.ci"),
        bundle_blake3: hex.clone(),
        iroh_blob_ticket: alloc::string::String::from("blobaaaa"),
        fabric_time_ms: 100,
        non_claims: alloc::vec![alloc::string::String::from("indexed only")],
    };
    assert_eq!(replay.schema, "aspen.mantle.flake-replay-index-entry.v1");

    let mut builder = super::MantleRemoteBuilders {
        schema: alloc::string::String::from(super::MantleRemoteBuilders::SCHEMA_VERSION),
        host: alloc::string::String::from("builder-1"),
        supported_systems: alloc::vec![alloc::string::String::from("x86_64-linux")],
        max_jobs: 16,
        speed_factor: 10,
        mandatory_features: alloc::vec![alloc::string::String::from("kvm")],
        seal_policy: super::strict_mantle_seal_policy(),
        ssh_host_key_blake3: hex,
        non_claims: alloc::vec::Vec::new(),
    };
    assert!(builder.is_valid_bounds());
    builder.max_jobs = 0;
    assert!(!builder.is_valid_bounds());
}
