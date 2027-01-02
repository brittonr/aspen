use super::*;

fn hash_of(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

struct SliceEntryFixture<'a> {
    action: &'a str,
    scope: &'a str,
    rule: &'a str,
    rev: &'a str,
}

fn slice_entry(spec: SliceEntryFixture<'_>) -> VatCapabilitySliceEntry {
    VatCapabilitySliceEntry::new(spec.action, spec.scope, hash_of(spec.rule), hash_of(spec.rev))
        .expect("valid slice entry")
}

// r[verify derive.aspen.early_cutoff]
#[test]
fn capability_footprint_digest_is_order_independent_and_rule_hash_decoupled() {
    let e1 = slice_entry(SliceEntryFixture {
        action: "document/read",
        scope: "did:key:z6Mk/docs/",
        rule: "rule-read-v1",
        rev: "rev-0",
    });
    let e2 = slice_entry(SliceEntryFixture {
        action: "document/write",
        scope: "did:key:z6Mk/docs/",
        rule: "rule-write-v1",
        rev: "rev-0",
    });

    let surface_v1 =
        VatCapabilityFootprintDigest::compute("vat-alpha", hash_of("policy-v1"), &[e1.clone(), e2.clone()])
            .expect("surface v1");

    // Reordered + duplicated entry under a different global policy_tree_hash:
    // surface_digest MUST remain identical so early cutoff triggers!
    let surface_v2 =
        VatCapabilityFootprintDigest::compute("vat-alpha", hash_of("policy-v2"), &[e2.clone(), e1.clone(), e2])
            .expect("surface v2");

    assert_eq!(surface_v1.surface_digest, surface_v2.surface_digest);
    assert_eq!(surface_v1.capability_count, 2);
    assert_eq!(surface_v2.capability_count, 2);
    assert!(
        surface_v1
            .verify_against(&[
                e1,
                slice_entry(SliceEntryFixture {
                    action: "document/write",
                    scope: "did:key:z6Mk/docs/",
                    rule: "rule-write-v1",
                    rev: "rev-0",
                })
            ])
            .is_ok()
    );
}

// r[verify derive.aspen.early_cutoff]
#[test]
fn rule_recut_hits_early_cutoff_for_invariant_vats_and_selectively_reruns_changed_vat() {
    let policy_v1 = hash_of("policy-tree-v1");
    let policy_v2 = hash_of("policy-tree-v2");

    let alpha_entries = vec![slice_entry(SliceEntryFixture {
        action: "ledger/read",
        scope: "vat://alpha/state",
        rule: "rule-alpha",
        rev: "rev-0",
    })];
    let beta_entries_v1 = vec![slice_entry(SliceEntryFixture {
        action: "ledger/write",
        scope: "vat://beta/state",
        rule: "rule-beta-v1",
        rev: "rev-0",
    })];
    let beta_entries_v2 = vec![slice_entry(SliceEntryFixture {
        action: "ledger/write",
        scope: "vat://beta/state",
        rule: "rule-beta-v2-tightened",
        rev: "rev-1",
    })];
    let gamma_entries = vec![slice_entry(SliceEntryFixture {
        action: "metrics/emit",
        scope: "vat://gamma/obs",
        rule: "rule-gamma",
        rev: "rev-0",
    })];

    let baselines = vec![
        VatBaselineState::new(
            VatCapabilityFootprintDigest::compute("vat-alpha", &policy_v1, &alpha_entries).expect("alpha v1"),
            hash_of("alpha-final-v1"),
        )
        .expect("baseline alpha"),
        VatBaselineState::new(
            VatCapabilityFootprintDigest::compute("vat-beta", &policy_v1, &beta_entries_v1).expect("beta v1"),
            hash_of("beta-final-v1"),
        )
        .expect("baseline beta"),
        VatBaselineState::new(
            VatCapabilityFootprintDigest::compute("vat-gamma", &policy_v1, &gamma_entries).expect("gamma v1"),
            hash_of("gamma-final-v1"),
        )
        .expect("baseline gamma"),
    ];

    // Pass target surfaces in unsorted order to verify deterministic output ordering.
    let targets = vec![
        VatCapabilityFootprintDigest::compute("vat-gamma", &policy_v2, &gamma_entries).expect("gamma v2"),
        VatCapabilityFootprintDigest::compute("vat-beta", &policy_v2, &beta_entries_v2).expect("beta v2"),
        VatCapabilityFootprintDigest::compute("vat-alpha", &policy_v2, &alpha_entries).expect("alpha v2"),
    ];

    let plan = RuleRecutSchedule::plan(&policy_v1, &policy_v2, &baselines, &targets).expect("policy rebase plan");
    assert!(plan.verify().is_ok());
    assert_eq!(plan.early_cutoff_count, 2);
    assert_eq!(plan.replay_required_count, 1);
    assert_eq!(plan.vats_hitting_early_cutoff(), vec!["vat-alpha", "vat-gamma"]);
    assert_eq!(plan.vats_requiring_replay(), vec!["vat-beta"]);

    assert_eq!(
        plan.decision_for_vat("vat-alpha"),
        Some(&VatRecutDecision::SkipEarlyCutoff {
            vat_id: "vat-alpha".to_string(),
            surface_digest: baselines[0].surface.surface_digest.clone(),
            reused_final_state_hash: hash_of("alpha-final-v1"),
        })
    );
    assert_eq!(
        plan.decision_for_vat("vat-beta"),
        Some(&VatRecutDecision::ReplayRequired {
            vat_id: "vat-beta".to_string(),
            old_surface_digest: Some(baselines[1].surface.surface_digest.clone()),
            new_surface_digest: targets[1].surface_digest.clone(),
            reason: VatPlaybackReason::CapabilitySurfaceChanged,
        })
    );
}

// r[verify derive.aspen.early_cutoff]
#[test]
fn new_vat_without_baseline_requires_playback_and_tampering_fails_closed() {
    let policy_v1 = hash_of("policy-v1");
    let policy_v2 = hash_of("policy-v2");
    let delta_entries = vec![slice_entry(SliceEntryFixture {
        action: "vat/spawn",
        scope: "vat://delta",
        rule: "rule-delta",
        rev: "rev-0",
    })];
    let target = VatCapabilityFootprintDigest::compute("vat-delta", &policy_v2, &delta_entries).expect("delta v2");

    let plan =
        RuleRecutSchedule::plan(&policy_v1, &policy_v2, &[], std::slice::from_ref(&target)).expect("plan with new vat");
    assert_eq!(plan.early_cutoff_count, 0);
    assert_eq!(plan.replay_required_count, 1);
    assert_eq!(
        plan.decision_for_vat("vat-delta"),
        Some(&VatRecutDecision::ReplayRequired {
            vat_id: "vat-delta".to_string(),
            old_surface_digest: None,
            new_surface_digest: target.surface_digest,
            reason: VatPlaybackReason::NewVatWithoutBaseline,
        })
    );

    // Tamper with plan_digest -> fails closed.
    let mut tampered_plan = plan.clone();
    tampered_plan.plan_digest = hash_of("tampered");
    assert!(matches!(tampered_plan.verify(), Err(RuleRecutFailure::PlanDigestMismatch { .. })));

    // Wrong policy_tree_hash on target surface -> fails closed.
    let mismatched_target = VatCapabilityFootprintDigest::compute("vat-delta", hash_of("wrong-policy"), &delta_entries)
        .expect("mismatched target");
    assert!(matches!(
        RuleRecutSchedule::plan(&policy_v1, &policy_v2, &[], &[mismatched_target]),
        Err(RuleRecutFailure::VatPolicyHashMismatch { .. })
    ));

    // Duplicate vat_id -> fails closed.
    let dup_a = VatCapabilityFootprintDigest::compute("vat-dup", &policy_v2, &delta_entries).expect("dup a");
    let dup_b = VatCapabilityFootprintDigest::compute("vat-dup", &policy_v2, &delta_entries).expect("dup b");
    assert!(matches!(
        RuleRecutSchedule::plan(&policy_v1, &policy_v2, &[], &[dup_a, dup_b]),
        Err(RuleRecutFailure::DuplicateVatId { .. })
    ));
}
