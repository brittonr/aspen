//! Unit tests for Flake-Replay indexing and malformed GC lease/path fail-closed cases.

use super::super::*;
use super::*;

fn sample_replay(replay_id: &str, schema: &str, host: &str, repo: &str, time_ms: u64) -> FlakeReplayRecord {
    FlakeReplayRecord {
        replay_id: alloc::string::String::from(replay_id),
        schema: alloc::string::String::from(schema),
        host: alloc::string::String::from(host),
        repo: alloc::string::String::from(repo),
        rev: alloc::string::String::from("076dea2d4"),
        target: alloc::string::String::from(".#checks.x86_64-linux.ci"),
        bundle_blake3: hex_digest(replay_id),
        iroh_blob_ticket: alloc::string::String::from("blobaaabbbccc123456"),
        fabric_time_ms: time_ms,
        non_claims: alloc::vec![alloc::string::String::from(
            "bundle digest indexed; remote fetch not verified"
        )],
    }
}

#[test]
fn flake_replay_record_and_index_validate_filter_and_reject_malformed_inputs() {
    let mut index = FlakeReplayIndex::new();
    let r1 = sample_replay("replay-001", FLAKE_REPLAY_V1_SCHEMA, "aspen1", "OnixResearch/mantle", 2_000);
    let mut r2 = sample_replay("debug-002", DEBUG_SNAPSHOT_V1_SCHEMA, "britton-desktop", "OnixResearch/aspen", 1_500);
    r2.iroh_blob_ticket = alloc::string::String::from("iroh://node1/blob/deadbeef");

    index.insert(r1.clone()).expect("insert r1");
    index.insert(r2.clone()).expect("insert r2");
    index.insert(r1.clone()).expect("idempotent re-insert");
    assert_eq!(index.count(), 2);

    let mut conflicting = r1.clone();
    conflicting.rev = alloc::string::String::from("deadbeef");
    assert!(matches!(index.insert(conflicting), Err(MantleCoordError::DuplicateReplayId(_))));

    let all = index.filter(None, None);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].replay_id, "debug-002");
    assert_eq!(all[1].replay_id, "replay-001");

    let by_repo = index.filter(Some("OnixResearch/mantle"), None);
    assert_eq!(by_repo.len(), 1);
    assert_eq!(by_repo[0].replay_id, "replay-001");

    let by_host = index.filter(None, Some("britton-desktop"));
    assert_eq!(by_host.len(), 1);
    assert_eq!(by_host[0].replay_id, "debug-002");

    let index_rev = FlakeReplayIndex::from_records([r2, r1]).expect("from_records");
    assert_eq!(index.index_digest_blake3(), index_rev.index_digest_blake3());
    assert_eq!(index.index_digest_blake3().len(), 64);

    let bad_schema = sample_replay("replay-bad", "mantle.unknown.v9", "aspen1", "repo", 1_000);
    assert!(matches!(bad_schema.validate(), Err(MantleCoordError::InvalidSchema { .. })));
    let colliding_kiln_schema = sample_replay("replay-kiln", "mantle.flake-replay.v1", "aspen1", "repo", 1_000);
    assert!(matches!(colliding_kiln_schema.validate(), Err(MantleCoordError::InvalidSchema { .. })));

    for bad_id in ["", ".", "..", ".hidden", "../escape", "a/b", "bad id"] {
        let bad = sample_replay(bad_id, FLAKE_REPLAY_V1_SCHEMA, "aspen1", "repo", 1_000);
        assert!(
            matches!(bad.validate(), Err(MantleCoordError::InvalidSafeStem { .. })),
            "expected InvalidSafeStem for `{bad_id}`"
        );
    }

    let mut bad_hash = sample_replay("replay-hash", FLAKE_REPLAY_V1_SCHEMA, "aspen1", "repo", 1_000);
    bad_hash.bundle_blake3 = alloc::string::String::from("not-a-blake3-hash");
    assert!(matches!(bad_hash.validate(), Err(MantleCoordError::InvalidHexDigest { .. })));

    for bad_ticket in [
        "",
        "blob",
        "iroh://",
        "https://example.com/blob",
        "blob abc",
        "iroh://a\0b",
    ] {
        let mut bad = sample_replay("replay-ticket", FLAKE_REPLAY_V1_SCHEMA, "aspen1", "repo", 1_000);
        bad.iroh_blob_ticket = alloc::string::String::from(bad_ticket);
        assert!(
            matches!(bad.validate(), Err(MantleCoordError::InvalidIrohTicket { .. })),
            "expected InvalidIrohTicket for `{bad_ticket}`"
        );
    }

    let mut blank_nc = sample_replay("replay-blank-nc", FLAKE_REPLAY_V1_SCHEMA, "aspen1", "repo", 1_000);
    blank_nc.non_claims = alloc::vec![alloc::string::String::from("   ")];
    assert!(matches!(blank_nc.validate(), Err(MantleCoordError::BlankNonClaim { index: 0 })));

    let mut bad_host = sample_replay("replay-bad-host", FLAKE_REPLAY_V1_SCHEMA, "aspen\n1", "repo", 1_000);
    assert!(matches!(bad_host.validate(), Err(MantleCoordError::EmptyField("host"))));
    bad_host.host = alloc::string::String::from("aspen1");
    bad_host.target = alloc::string::String::from("   ");
    assert!(matches!(bad_host.validate(), Err(MantleCoordError::EmptyField("target"))));
}

#[test]
fn malformed_leases_candidate_roots_protected_paths_and_trailing_slashes_fail_closed() {
    let mut bad_lease = sample_lease("bad-lease", &["/nix/store/aaa"], 1_000, 5_000);
    bad_lease.schema = alloc::string::String::from("wrong.schema.v0");
    let empty_plan = sample_plan(&[], 2_000);
    assert!(!evaluate_gc_plan_safety(&empty_plan, core::slice::from_ref(&bad_lease), &[], &[]).is_allowed());

    let inverted_lease = sample_lease("inverted", &["/nix/store/aaa"], 5_000, 1_000);
    assert!(!evaluate_gc_plan_safety(&empty_plan, core::slice::from_ref(&inverted_lease), &[], &[]).is_allowed());

    let zero_ttl_lease = sample_lease("zero-ttl", &["/nix/store/aaa"], 5_000, 5_000);
    assert!(zero_ttl_lease.validate().is_err());
    assert!(!evaluate_gc_plan_safety(&empty_plan, core::slice::from_ref(&zero_ttl_lease), &[], &[]).is_allowed());

    let future_created_lease = sample_lease("skewed-clock", &["/nix/store/skewed"], 5_000, 10_000);
    assert!(future_created_lease.is_active(2_000));
    let skewed_plan = sample_plan(&["/nix/store/skewed"], 2_000);
    assert!(
        !evaluate_gc_plan_safety(&skewed_plan, core::slice::from_ref(&future_created_lease), &[], &[]).is_allowed()
    );

    let unsafe_lease = sample_lease("unsafe-pin", &["/nix/store/../etc/passwd"], 1_000, 5_000);
    assert!(!evaluate_gc_plan_safety(&empty_plan, core::slice::from_ref(&unsafe_lease), &[], &[]).is_allowed());

    let bad_candidates = alloc::vec![alloc::string::String::from("relative/candidate")];
    assert!(!evaluate_gc_plan_safety(&empty_plan, &[], &bad_candidates, &[]).is_allowed());

    let bad_protected = alloc::vec![alloc::string::String::from("/nix/store/../tcb")];
    assert!(!evaluate_gc_plan_safety(&empty_plan, &[], &[], &bad_protected).is_allowed());

    let lease = sample_lease("slash-lease", &["/nix/store/aaa-pkg/"], 1_000, 5_000);
    let plan_with_slash = sample_plan(&["/nix/store/aaa-pkg"], 2_000);
    let dec = evaluate_gc_plan_safety(&plan_with_slash, core::slice::from_ref(&lease), &[], &[]);
    assert!(!dec.is_allowed());
    assert_eq!(dec.conflicting_paths(), &[alloc::string::String::from("/nix/store/aaa-pkg")]);

    let mut blank_override = sample_plan(&["/nix/store/ok"], 2_000);
    blank_override.override_reason = Some(alloc::string::String::from("  "));
    blank_override.non_claims = alloc::vec![alloc::string::String::from("valid non-claim")];
    assert!(!evaluate_gc_plan_safety(&blank_override, &[], &[], &[]).is_allowed());

    let mut bad_store_dir = sample_plan(&["/nix/store/ok"], 2_000);
    bad_store_dir.store_dir = alloc::string::String::from("relative/store");
    assert!(!evaluate_gc_plan_safety(&bad_store_dir, &[], &[], &[]).is_allowed());
}

// r[verify molten.kamacite.vein_generated_nostd_domain_types]
#[test]
fn kamacite_mantle_gc_lease_and_flake_replay_record_parity() {
    assert_eq!(MANTLE_GC_LEASE_SCHEMA, kamacite_core::fleet_domain_types::MantleGcLease::SCHEMA_VERSION);
    assert_eq!(FLAKE_REPLAY_V1_SCHEMA, kamacite_core::fleet_domain_types::FlakeReplayRecord::SCHEMA_VERSION);
    assert_eq!(KAMACITE_FLEET_DOMAIN_SCHEMA_BLAKE3, kamacite_core::fleet_domain_types::SCHEMA_BLAKE3);

    // MantleGcLease is directly the Kamacite domain type (zero hand-forked shadow struct).
    let lease: kamacite_core::fleet_domain_types::MantleGcLease =
        sample_lease("kamacite-lease-1", &["/nix/store/aaa"], 1_000, 5_000);
    assert!(lease.validate().is_ok());
    assert!(lease.is_active(2_000));
    assert!(lease.is_expired(5_000));

    // FlakeReplayRecord converts losslessly to/from KamaciteFlakeReplayRecord with bit-identical
    // envelopes.
    let record = sample_replay("kamacite-replay-1", FLAKE_REPLAY_V1_SCHEMA, "aspen1", "OnixResearch/aspen", 3_000);
    let kamacite = KamaciteFlakeReplayRecord::try_from(&record).expect("valid record converts to Kamacite");
    assert_eq!(kamacite.bundle_blake3.as_str(), record.bundle_blake3.as_str());
    assert_eq!(FlakeReplayRecord::from(&kamacite), record);

    let env_aspen = encode_flake_replay_record_envelope(&record).expect("encode aspen envelope");
    let env_kamacite = encode_kamacite_flake_replay_record_envelope(&kamacite).expect("encode kamacite envelope");
    assert_eq!(env_aspen.canonical_bytes(), env_kamacite.canonical_bytes());

    let (decoded_kamacite, _) =
        decode_kamacite_flake_replay_record_envelope(env_aspen.canonical_bytes()).expect("decode kamacite envelope");
    assert_eq!(decoded_kamacite, kamacite);

    let mut invalid = record;
    invalid.bundle_blake3 = alloc::string::String::from("UPPERCASE_INVALID");
    assert!(KamaciteFlakeReplayRecord::try_from(&invalid).is_err());
}
