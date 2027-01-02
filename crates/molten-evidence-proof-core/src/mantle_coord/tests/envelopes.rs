//! Unit tests for `molten mantle-coord` `kamacite-preserves-packed-canonical-v2` `vein_envelope`
//! GC leases, fences, GC receipts, and Flake-Replay indexes with fail-closed stale-fence and
//! mutated-payload denials.
// r[verify molten.preserves.kamacite_envelope_canonical_v2]
// r[verify molten.preserves.mantle_coord_and_rising_tide_envelopes]

use super::super::*;
use super::*;

fn sample_replay_record(replay_id: &str) -> FlakeReplayRecord {
    FlakeReplayRecord {
        replay_id: alloc::string::String::from(replay_id),
        schema: alloc::string::String::from(FLAKE_REPLAY_V1_SCHEMA),
        host: alloc::string::String::from("aspen1"),
        repo: alloc::string::String::from("OnixResearch/aspen"),
        rev: alloc::string::String::from("19bf53723"),
        target: alloc::string::String::from(".#checks.x86_64-linux.ci"),
        bundle_blake3: hex_digest(replay_id),
        iroh_blob_ticket: alloc::string::String::from("blob123456789abcdef"),
        fabric_time_ms: 4_200,
        non_claims: alloc::vec![alloc::string::String::from("bundle indexed locally")],
    }
}

#[test]
fn mantle_coord_round_trip_and_bind_gc_receipt_digests() {
    let lease = sample_lease("build-active-1", &["/nix/store/aaa-active-build"], LeaseWindow {
        created_at_ms: 1_000,
        expires_at_ms: 10_000,
    });
    let plan = sample_plan(&["/nix/store/zzz-stale-pkg"], 5_000);
    let mut index = FlakeReplayIndex::new();
    let record = sample_replay_record("replay-001");
    index.insert(record.clone()).expect("insert replay record");

    let lease_env = encode_gc_lease_envelope(&lease).expect("encode lease");
    let plan_env = encode_gc_plan_envelope(&plan).expect("encode plan");
    let rec_env = encode_flake_replay_record_envelope(&record).expect("encode replay record");
    let idx_env = encode_flake_replay_index_envelope(&index).expect("encode replay index");

    let (dec_lease, dec_lease_env) = decode_gc_lease_envelope(lease_env.canonical_bytes()).expect("decode lease");
    assert_eq!(dec_lease, lease);
    assert_eq!(dec_lease_env.envelope_digest(), lease_env.envelope_digest());

    let (dec_plan, dec_plan_env) = decode_gc_plan_envelope(plan_env.canonical_bytes()).expect("decode plan");
    assert_eq!(dec_plan, plan);
    assert_eq!(dec_plan_env.envelope_digest(), plan_env.envelope_digest());

    let (dec_rec, dec_rec_env) =
        decode_flake_replay_record_envelope(rec_env.canonical_bytes()).expect("decode replay record");
    assert_eq!(dec_rec, record);
    assert_eq!(dec_rec_env.envelope_digest(), rec_env.envelope_digest());

    let (dec_idx, dec_idx_env) =
        decode_flake_replay_index_envelope(idx_env.canonical_bytes()).expect("decode replay index");
    assert_eq!(dec_idx, index);
    assert_eq!(dec_idx_env.envelope_digest(), idx_env.envelope_digest());

    let lease_slices = [lease_env.canonical_bytes()];
    let receipt = evaluate_gc_plan_envelope_safety(&MantleGcEnvelopeRequest {
        plan_envelope_bytes: plan_env.canonical_bytes(),
        lease_envelope_bytes: &lease_slices,
        flake_replay_index_envelope_bytes: Some(idx_env.canonical_bytes()),
        required_min_fence: 4,
        candidate_roots: &[],
        protected_paths: &[],
    })
    .expect("evaluate envelope safety");

    assert!(receipt.decision.is_allowed());
    assert_eq!(receipt.plan_envelope_digest, *plan_env.envelope_digest());
    assert_eq!(receipt.lease_envelope_digests, alloc::vec![lease_env.envelope_digest().clone()]);
    assert_eq!(receipt.flake_replay_index_digest, Some(idx_env.envelope_digest().clone()));

    let round_tripped =
        decode_gc_receipt_envelope(receipt.decision_envelope.canonical_bytes()).expect("decode receipt");
    assert_eq!(round_tripped, receipt);
}

#[test]
fn stale_fence_denies_gc_sweep_fail_closed_with_exact_diagnostic() {
    let lease = sample_lease("build-1", &["/nix/store/aaa-active"], LeaseWindow {
        created_at_ms: 1_000,
        expires_at_ms: 10_000,
    });
    let plan = sample_plan(&["/nix/store/zzz-stale"], 5_000); // generation_fence = 4
    let lease_env = encode_gc_lease_envelope(&lease).expect("encode lease");
    let plan_env = encode_gc_plan_envelope(&plan).expect("encode plan");
    let lease_slices = [lease_env.canonical_bytes()];

    let err = evaluate_gc_plan_envelope_safety(&MantleGcEnvelopeRequest {
        plan_envelope_bytes: plan_env.canonical_bytes(),
        lease_envelope_bytes: &lease_slices,
        flake_replay_index_envelope_bytes: None,
        required_min_fence: 5,
        candidate_roots: &[],
        protected_paths: &[],
    })
    .expect_err("stale fence must deny fail-closed");

    assert_eq!(err, MantleCoordError::StaleGenerationFence {
        host: alloc::string::String::from("britton-desktop"),
        submitted_fence: 4,
        required_min_fence: 5,
    });
}

#[test]
fn mutated_flake_replay_or_lease_envelope_and_trailing_bytes_deny_fail_closed() {
    let lease = sample_lease("build-1", &["/nix/store/aaa-active"], LeaseWindow {
        created_at_ms: 1_000,
        expires_at_ms: 10_000,
    });
    let plan = sample_plan(&["/nix/store/zzz-stale"], 5_000);
    let mut index = FlakeReplayIndex::new();
    index.insert(sample_replay_record("replay-001")).expect("insert replay");

    let lease_env = encode_gc_lease_envelope(&lease).expect("encode lease");
    let plan_env = encode_gc_plan_envelope(&plan).expect("encode plan");
    let idx_env = encode_flake_replay_index_envelope(&index).expect("encode index");

    // Single-byte mutation inside FlakeReplayRecord payload inside FlakeReplayIndex envelope.
    let mut mutated_idx = idx_env.to_canonical_bytes();
    let pos = mutated_idx.windows(10).position(|window| window == b"replay-001").expect("locate replay id");
    mutated_idx[pos + 9] = b'2';
    let lease_slices = [lease_env.canonical_bytes()];
    let err = evaluate_gc_plan_envelope_safety(&MantleGcEnvelopeRequest {
        plan_envelope_bytes: plan_env.canonical_bytes(),
        lease_envelope_bytes: &lease_slices,
        flake_replay_index_envelope_bytes: Some(&mutated_idx),
        required_min_fence: 4,
        candidate_roots: &[],
        protected_paths: &[],
    })
    .expect_err("mutated FlakeReplayRecord must deny fail-closed");
    assert!(matches!(
        err,
        MantleCoordError::Envelope(molten_preserves_core::kamacite_v2::VeinEnvelopeError::PayloadDigestMismatch { .. })
    ));

    // Single-byte mutation inside MantleGcLease envelope.
    let mut mutated_lease = lease_env.to_canonical_bytes();
    let lease_pos = mutated_lease.windows(7).position(|window| window == b"build-1").expect("locate lease id");
    mutated_lease[lease_pos + 6] = b'9';
    let bad_lease_slices = [mutated_lease.as_slice()];
    let lease_err = evaluate_gc_plan_envelope_safety(&MantleGcEnvelopeRequest {
        plan_envelope_bytes: plan_env.canonical_bytes(),
        lease_envelope_bytes: &bad_lease_slices,
        flake_replay_index_envelope_bytes: None,
        required_min_fence: 4,
        candidate_roots: &[],
        protected_paths: &[],
    })
    .expect_err("mutated lease envelope must deny fail-closed");
    assert!(matches!(
        lease_err,
        MantleCoordError::Envelope(molten_preserves_core::kamacite_v2::VeinEnvelopeError::PayloadDigestMismatch { .. })
    ));

    // Trailing bytes on plan envelope deny fail-closed.
    let mut trailing_plan = plan_env.to_canonical_bytes();
    trailing_plan.push(0x00);
    let trail_err = evaluate_gc_plan_envelope_safety(&MantleGcEnvelopeRequest {
        plan_envelope_bytes: &trailing_plan,
        lease_envelope_bytes: &lease_slices,
        flake_replay_index_envelope_bytes: None,
        required_min_fence: 4,
        candidate_roots: &[],
        protected_paths: &[],
    })
    .expect_err("trailing bytes must deny fail-closed");
    assert!(matches!(
        trail_err,
        MantleCoordError::Envelope(molten_preserves_core::kamacite_v2::VeinEnvelopeError::Decode(_))
    ));

    // Uppercase or double-prefixed b3:b3: plan digest denies fail-closed at encode time.
    let mut bad_plan = plan.clone();
    bad_plan.plan_digest_blake3 = alloc::format!("b3:b3:{}", plan.plan_digest_blake3);
    assert!(encode_gc_plan_envelope(&bad_plan).is_err());
}
