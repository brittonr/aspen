//! Unit tests for Mantle GC coordination and Flake-Replay index.

mod cases;
mod envelopes;

use super::*;

pub(super) fn hex_digest(label: &str) -> alloc::string::String {
    alloc::string::String::from(blake3::hash(label.as_bytes()).to_hex().as_str())
}

#[derive(Clone, Copy)]
pub(super) struct LeaseWindow {
    pub(super) created_at_ms: u64,
    pub(super) expires_at_ms: u64,
}

pub(super) fn sample_lease(lease_id: &str, pinned: &[&str], window: LeaseWindow) -> MantleGcLease {
    MantleGcLease {
        schema: alloc::string::String::from(MANTLE_GC_LEASE_SCHEMA),
        lease_id: alloc::string::String::from(lease_id),
        host: alloc::string::String::from("aspen1"),
        pinned_store_paths: pinned.iter().map(|s| alloc::string::String::from(*s)).collect(),
        created_at_ms: window.created_at_ms,
        expires_at_ms: window.expires_at_ms,
    }
}

pub(super) fn sample_plan(evict: &[&str], fabric_time_ms: u64) -> MantleGcPlan {
    MantleGcPlan {
        host: alloc::string::String::from("britton-desktop"),
        store_dir: alloc::string::String::from("/nix/store"),
        plan_digest_blake3: hex_digest("gc-plan-v1"),
        evict_paths: evict.iter().map(|s| alloc::string::String::from(*s)).collect(),
        generation_fence: 4,
        fabric_time_ms,
        override_reason: None,
        non_claims: alloc::vec::Vec::new(),
    }
}

#[test]
fn allow_when_evict_paths_are_disjoint_and_deterministic_digest_is_stable() {
    let lease_a = sample_lease("build-a", &["/nix/store/aaa-active-build"], LeaseWindow {
        created_at_ms: 1_000,
        expires_at_ms: 10_000,
    });
    let lease_b = sample_lease("build-b", &["/nix/store/bbb-other-build"], LeaseWindow {
        created_at_ms: 1_000,
        expires_at_ms: 10_000,
    });
    let candidates = alloc::vec![alloc::string::String::from("/nix/store/ccc-rising-tide-candidate")];
    let protected = alloc::vec![
        alloc::string::String::from("/etc/onixos/fleet-tcb-ca-path"),
        alloc::string::String::from("/nix/store/ddd-onixos-rescue"),
    ];

    let plan_1 = sample_plan(&["/nix/store/zzz-stale-pkg", "/nix/store/aaa-active-build-old"], 5_000);
    let plan_2 = sample_plan(&["/nix/store/aaa-active-build-old", "/nix/store/zzz-stale-pkg"], 5_000);

    let dec_1 = evaluate_gc_plan_safety(&plan_1, &[lease_a.clone(), lease_b.clone()], &candidates, &protected);
    let dec_2 = evaluate_gc_plan_safety(&plan_2, &[lease_b, lease_a], &candidates, &protected);

    assert!(dec_1.is_allowed());
    assert_eq!(dec_1, dec_2, "decision and BLAKE3 digest must be independent of input ordering");
    if let GcSafetyDecision::Allow {
        generation_fence,
        decision_digest_blake3,
        active_lease_ids,
        ..
    } = dec_1
    {
        assert_eq!(generation_fence, 5);
        assert_eq!(decision_digest_blake3.len(), 64);
        assert_eq!(active_lease_ids, alloc::vec![
            alloc::string::String::from("build-a"),
            alloc::string::String::from("build-b")
        ]);
    } else {
        panic!("expected Allow");
    }
}

#[test]
fn unexpired_lease_denies_exact_and_subtree_overlap_while_expired_lease_allows() {
    let lease = sample_lease("build-1", &["/nix/store/aaa-pkg"], LeaseWindow {
        created_at_ms: 1_000,
        expires_at_ms: 5_000,
    });

    let exact_plan = sample_plan(&["/nix/store/aaa-pkg", "/nix/store/zzz-ok"], 4_999);
    let exact_dec = evaluate_gc_plan_safety(&exact_plan, core::slice::from_ref(&lease), &[], &[]);
    assert!(!exact_dec.is_allowed());
    assert_eq!(exact_dec.conflicting_paths(), &[alloc::string::String::from("/nix/store/aaa-pkg")]);
    assert!(exact_dec.reason().expect("reason").contains("build-1"));

    let sub_plan = sample_plan(&["/nix/store/aaa-pkg/lib/foo.so"], 4_999);
    let sub_dec = evaluate_gc_plan_safety(&sub_plan, core::slice::from_ref(&lease), &[], &[]);
    assert!(!sub_dec.is_allowed());
    assert_eq!(sub_dec.conflicting_paths(), &[alloc::string::String::from("/nix/store/aaa-pkg/lib/foo.so")]);

    let parent_plan = sample_plan(&["/nix/store"], 4_999);
    let parent_dec = evaluate_gc_plan_safety(&parent_plan, core::slice::from_ref(&lease), &[], &[]);
    assert!(!parent_dec.is_allowed());

    let expired_plan = sample_plan(&["/nix/store/aaa-pkg"], 5_000);
    let expired_dec = evaluate_gc_plan_safety(&expired_plan, core::slice::from_ref(&lease), &[], &[]);
    assert!(expired_dec.is_allowed());
}

#[test]
fn unpromoted_candidate_root_and_protected_tcb_paths_deny_eviction() {
    let candidates = alloc::vec![alloc::string::String::from("/nix/store/cand-rising-tide-gen42")];
    let protected = alloc::vec![
        alloc::string::String::from("/etc/onixos/fleet-tcb-ca-path"),
        alloc::string::String::from("/nix/store/tcb-onixos-rescue"),
    ];

    let plan_cand = sample_plan(&["/nix/store/cand-rising-tide-gen42"], 2_000);
    let dec_cand = evaluate_gc_plan_safety(&plan_cand, &[], &candidates, &protected);
    assert!(!dec_cand.is_allowed());
    assert_eq!(dec_cand.conflicting_paths(), &[alloc::string::String::from("/nix/store/cand-rising-tide-gen42")]);
    assert!(dec_cand.reason().expect("reason").contains("Rising-Tide candidate"));

    let plan_tcb = sample_plan(&["/etc/onixos/fleet-tcb-ca-path", "/nix/store/tcb-onixos-rescue"], 2_000);
    let dec_tcb = evaluate_gc_plan_safety(&plan_tcb, &[], &candidates, &protected);
    assert!(!dec_tcb.is_allowed());
    assert_eq!(dec_tcb.conflicting_paths().len(), 2);
    assert!(dec_tcb.reason().expect("reason").contains("protected TCB/rescue"));
}

#[test]
fn invalid_digest_unsafe_paths_override_without_non_claims_and_fence_overflow_all_deny() {
    let mut bad_hex = sample_plan(&["/nix/store/ok"], 2_000);
    bad_hex.plan_digest_blake3 = alloc::string::String::from("ABCD");
    assert!(!evaluate_gc_plan_safety(&bad_hex, &[], &[], &[]).is_allowed());

    let mut upper_hex = sample_plan(&["/nix/store/ok"], 2_000);
    upper_hex.plan_digest_blake3 = hex_digest("plan").to_uppercase();
    assert!(!evaluate_gc_plan_safety(&upper_hex, &[], &[], &[]).is_allowed());

    for bad_path in ["nix/store/rel", "/nix/store/../etc/shadow", "/", "/nix/store/bad\0path"] {
        let plan = sample_plan(&[bad_path], 2_000);
        let dec = evaluate_gc_plan_safety(&plan, &[], &[], &[]);
        assert!(!dec.is_allowed(), "expected deny for unsafe evict path `{bad_path}`");
        assert_eq!(dec.conflicting_paths(), &[alloc::string::String::from(bad_path)]);
    }

    let mut override_no_nc = sample_plan(&["/nix/store/ok"], 2_000);
    override_no_nc.override_reason = Some(alloc::string::String::from("emergency disk pressure"));
    let dec_no_nc = evaluate_gc_plan_safety(&override_no_nc, &[], &[], &[]);
    assert!(!dec_no_nc.is_allowed());
    assert!(dec_no_nc.reason().expect("reason").contains("non_claims"));

    let mut override_with_nc = override_no_nc;
    override_with_nc.non_claims = alloc::vec![alloc::string::String::from(
        "manual disk recovery; offline hosts not polled"
    )];
    assert!(evaluate_gc_plan_safety(&override_with_nc, &[], &[], &[]).is_allowed());

    let mut overflow_plan = sample_plan(&["/nix/store/ok"], 2_000);
    overflow_plan.generation_fence = u64::MAX;
    assert!(!evaluate_gc_plan_safety(&overflow_plan, &[], &[], &[]).is_allowed());
}
