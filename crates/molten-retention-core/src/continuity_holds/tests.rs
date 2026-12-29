use molten_preserves_core::identity::ContentRef;

use super::*;
use crate::vocab::CLASS_REPLAY_SNAPSHOT;

fn cref(ch: char) -> ContentRef {
    let hex: String = core::iter::repeat_n(ch, 64).collect();
    ContentRef::from_hex(&hex).expect("valid hex ref")
}

fn hold_request(name: &str, blob_char: char, expires_at_tick: u64) -> ContinuitySnapshotHoldRequest {
    ContinuitySnapshotHoldRequest {
        hold_name: name.to_string(),
        commit_ref: cref('1'),
        prolly_root_ref: cref('2'),
        prolly_subtree_refs: vec![cref('3'), cref('4')],
        mantle_blob_refs: vec![MantleCasBlobRef {
            blob_ref: cref(blob_char),
            bao_outboard_ref: Some(cref('b')),
            byte_len: 4_096,
        }],
        retention_class: CLASS_REPLAY_SNAPSHOT.to_string(),
        owner_ref: cref('a'),
        policy_refs: vec![cref('c')],
        evidence_refs: vec![cref('d')],
        expires_at_tick,
        has_authority: true,
    }
}

// r[verify molten.world_commit.continuity_snapshot_retention]
// r[verify molten.world_commit.mantle_cas_gc_root_coordination]
#[test]
fn active_retention_hold_pins_mantle_cas_closure_against_host_gc() {
    let mut ledger = ContinuityRetentionLedger::new();
    let req = hold_request("workspace.alice.snap1", '5', 1_000);
    let reg = ledger.register_hold(&req, 100).expect("register hold");
    assert_eq!(reg.hold_name, "workspace.alice.snap1");
    assert!(reg.receipt_ref.as_str().starts_with("blake3:"));

    let manifest = ledger.gc_root_manifest();
    assert!(manifest.protected_commit_refs.contains(&cref('1')));
    assert!(manifest.protected_prolly_refs.contains(&cref('2')));
    assert!(manifest.protected_prolly_refs.contains(&cref('3')));
    assert!(manifest.protected_mantle_blob_refs.contains(&cref('5')));
    assert!(manifest.protected_mantle_blob_refs.contains(&cref('b')));

    let unreferenced = cref('f');
    let report = ledger.evaluate_sweep_candidates(&[
        cref('1'),
        cref('2'),
        cref('3'),
        cref('5'),
        cref('b'),
        unreferenced.clone(),
    ]);
    assert_eq!(report.sweep_eligible_refs, vec![unreferenced]);
    assert_eq!(report.protected_refs.len(), 5);
}

// r[verify molten.world_commit.mantle_cas_gc_root_coordination]
#[test]
fn unauthorized_or_stale_hold_release_denies_and_preserves_gc_root_pins() {
    let mut ledger = ContinuityRetentionLedger::new();
    let reg = ledger.register_hold(&hold_request("workspace.alice.snap1", '5', 1_000), 100).expect("register");
    let manifest_before = ledger.gc_root_manifest();

    // 1. Missing authority denies fail-closed and preserves pins.
    let unauth = ledger
        .release_hold(
            &ContinuityHoldReleaseRequest {
                hold_name: "workspace.alice.snap1".to_string(),
                hold_ref: reg.hold_ref.clone(),
                requester_ref: cref('e'),
                authority_evidence_refs: vec![cref('d')],
                has_retention_authority: false,
            },
            120,
        )
        .expect_err("unauthorized release must deny");
    assert_eq!(unauth.decision, "deny");
    assert_eq!(unauth.release_reason, "missing-retention-authority");
    assert_eq!(ledger.gc_root_manifest(), manifest_before);

    // 2. Stale hold_ref denies fail-closed and preserves pins.
    let stale = ledger
        .release_hold(
            &ContinuityHoldReleaseRequest {
                hold_name: "workspace.alice.snap1".to_string(),
                hold_ref: cref('9'),
                requester_ref: cref('e'),
                authority_evidence_refs: vec![cref('d')],
                has_retention_authority: true,
            },
            130,
        )
        .expect_err("stale hold_ref must deny");
    assert_eq!(stale.decision, "deny");
    assert_eq!(stale.release_reason, "stale-hold-ref");
    assert_eq!(ledger.gc_root_manifest(), manifest_before);

    // 3. Valid authority + exact hold_ref releases and makes blob sweep-eligible.
    let released = ledger
        .release_hold(
            &ContinuityHoldReleaseRequest {
                hold_name: "workspace.alice.snap1".to_string(),
                hold_ref: reg.hold_ref,
                requester_ref: cref('e'),
                authority_evidence_refs: vec![cref('d')],
                has_retention_authority: true,
            },
            140,
        )
        .expect("authorized release succeeds");
    assert_eq!(released.decision, "pass");
    assert_eq!(ledger.evaluate_sweep_candidates(&[cref('5')]).sweep_eligible_refs, vec![cref('5')]);
}

// r[verify molten.world_commit.mantle_cas_gc_root_coordination]
#[test]
fn bounded_ttl_prevents_unbounded_gc_root_leakage_and_rejects_raw_paths() {
    assert!(MantleCasBlobRef::parse("/var/lib/aspen/blob.bin", None, 64).is_err());
    assert!(
        MantleCasBlobRef::parse("blake3:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", None, 64)
            .is_err()
    );

    let mut ledger = ContinuityRetentionLedger::new();
    let over_ttl = hold_request("too.long", '5', 100 + MAX_CONTINUITY_HOLD_TTL_TICKS + 1);
    assert!(ledger.register_hold(&over_ttl, 100).is_err());

    ledger.register_hold(&hold_request("bounded.hold", '5', 500), 100).expect("bounded hold registers");
    let expired = ledger.expire_holds(500).expect("expire at tick 500");
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].release_reason, "ttl-expired");
    assert_eq!(ledger.evaluate_sweep_candidates(&[cref('5')]).sweep_eligible_refs, vec![cref('5')]);
}
