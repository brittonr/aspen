use super::*;

struct SampleGrantSpec {
    epoch: u64,
    issued_at_secs: u64,
    expires_at_secs: u64,
}

fn sample_grant(spec: SampleGrantSpec) -> molten_capability_authority_core::hot_rotation::UcanGrantState {
    molten_capability_authority_core::hot_rotation::UcanGrantState {
        grant_id: format!("grant-op-{}", spec.epoch),
        grant_ref: ref_for(&format!("grant-ref-{}", spec.epoch)),
        subject_ref: ref_for("subject-node-1"),
        issuer_ref: ref_for("issuer-cluster"),
        scope: String::from("coord/raft"),
        epoch: spec.epoch,
        issued_at_secs: spec.issued_at_secs,
        expires_at_secs: spec.expires_at_secs,
        revocation_epoch: 1,
        parent_grant_ref: None,
    }
}

fn sample_policy() -> molten_capability_authority_core::hot_rotation::UcanHotRotationPolicy {
    molten_capability_authority_core::hot_rotation::UcanHotRotationPolicy {
        grant_ttl_secs: 3_600,
        rotation_lead_secs: 300,
        max_clock_skew_secs: 30,
    }
}

fn admitted_startup_decision() -> StartupProductionDecision {
    let binding = ref_for("source-binding-v1");
    let policy = ref_for("committed-policy-v1");
    StartupProductionDecision::decide_once_at_startup(&StartupProductionDecisionInput {
        observed_source_binding_ref: &binding,
        committed_expected_binding_ref: &binding,
        committed_policy_ref: &policy,
        is_signed_source_verified: true,
    })
    .expect("admitted startup decision")
}

fn denied_startup_decision() -> StartupProductionDecision {
    let observed = ref_for("source-binding-drifted");
    let expected = ref_for("source-binding-expected");
    let policy = ref_for("committed-policy-v1");
    StartupProductionDecision::decide_once_at_startup(&StartupProductionDecisionInput {
        observed_source_binding_ref: &observed,
        committed_expected_binding_ref: &expected,
        committed_policy_ref: &policy,
        is_signed_source_verified: true,
    })
    .expect("bound denial startup decision")
}

// r[verify molten.authority.zero_downtime_hot_renewal]
// r[verify molten.node_runtime.in_place_credential_reload]
#[test]
fn rotates_in_place_coalesces_watch_and_keeps_startup_decision_immutable() {
    let startup = admitted_startup_decision();
    let hub = OperationalGrantHub::new(
        sample_grant(SampleGrantSpec {
            epoch: 1,
            issued_at_secs: 1_000,
            expires_at_secs: 4_000,
        }),
        startup.clone(),
        sample_policy(),
        1_500,
    )
    .expect("init hub");
    let mut watcher = hub.subscribe();
    assert!(!watcher.has_changed());

    assert_eq!(
        hub.admit_effect("coord/raft/write", 3_500),
        molten_capability_authority_core::cadence::OperationalEffectDecision::Admitted {
            grant_state: molten_capability_authority_core::cadence::OperationalGrantState::Active,
            generation_epoch: 1,
            grant_epoch: 1,
        }
    );

    let plan1 = hub.evaluate_fsm(3_800).rotation_plan.expect("rotation plan");
    let mut next_g2 = sample_grant(SampleGrantSpec {
        epoch: plan1.next_epoch,
        issued_at_secs: 3_800,
        expires_at_secs: 7_000,
    });
    next_g2.grant_id = plan1.next_grant_id.clone();

    let mut bad_grant = next_g2.clone();
    bad_grant.epoch = 1;
    assert!(matches!(
        hub.reload_grant_with_plan(&plan1, bad_grant, 3_800),
        Err(molten_capability_authority_core::hot_rotation::HotRotationDenial::EpochRegression { .. })
    ));
    assert_eq!(hub.current_grant_set().generation_epoch(), 1);

    let swapped2 = hub.reload_grant_with_plan(&plan1, next_g2, 3_800).expect("swap to gen 2");
    assert_eq!(swapped2.generation_epoch(), 2);
    assert_eq!(swapped2.startup_decision(), &startup);
    assert_eq!(hub.startup_decision(), &startup);

    // Second swap before watcher observes coalesces directly to generation 3 (zero buffering).
    let plan2 = hub.evaluate_fsm(6_800).rotation_plan.expect("plan 2");
    let mut next_g3 = sample_grant(SampleGrantSpec {
        epoch: plan2.next_epoch,
        issued_at_secs: 6_800,
        expires_at_secs: 10_000,
    });
    next_g3.grant_id = plan2.next_grant_id.clone();
    let swapped3 = hub.reload_grant_with_plan(&plan2, next_g3, 6_800).expect("swap to gen 3");
    assert_eq!(swapped3.generation_epoch(), 3);
    assert!(watcher.has_changed());
    let observed = watcher.try_recv_latest().expect("latest generation");
    assert_eq!(observed.generation_epoch(), 3);
    assert_eq!(watcher.try_recv_latest(), None);

    assert!(matches!(
        hub.admit_effect("coord/raft/write", 10_000),
        molten_capability_authority_core::cadence::OperationalEffectDecision::Denied {
            grant_state: molten_capability_authority_core::cadence::OperationalGrantState::ExpiredNewOpsDenied,
            reason: molten_capability_authority_core::cadence::OperationalEffectDenial::OperationalGrantExpired { .. },
        }
    ));

    let active_ref = hub.current_grant_set().active_grant().grant_ref.clone();
    let _ver = hub.revoke_ref(active_ref);
    assert!(matches!(
        hub.admit_effect("coord/raft/write", 7_500),
        molten_capability_authority_core::cadence::OperationalEffectDecision::Denied {
            grant_state: molten_capability_authority_core::cadence::OperationalGrantState::Revoked,
            reason: molten_capability_authority_core::cadence::OperationalEffectDenial::OperationalGrantRevoked { .. },
        }
    ));
}

// r[verify molten.authority.zero_downtime_hot_renewal]
// r[verify molten.node_runtime.in_place_credential_reload]
#[test]
fn cannot_overturn_startup_production_bound_denial() {
    let denied = denied_startup_decision();
    assert!(!denied.is_admitted());
    let hub = OperationalGrantHub::new(
        sample_grant(SampleGrantSpec {
            epoch: 1,
            issued_at_secs: 1_000,
            expires_at_secs: 4_000,
        }),
        denied.clone(),
        sample_policy(),
        1_500,
    )
    .expect("init denied hub");

    let plan = hub.evaluate_fsm(3_800).rotation_plan.expect("plan");
    let mut next_grant = sample_grant(SampleGrantSpec {
        epoch: plan.next_epoch,
        issued_at_secs: 3_800,
        expires_at_secs: 7_000,
    });
    next_grant.grant_id = plan.next_grant_id.clone();
    let swapped = hub.reload_grant_with_plan(&plan, next_grant, 3_800).expect("swap operational grant");
    assert_eq!(swapped.generation_epoch(), 2);
    assert_eq!(swapped.startup_decision(), &denied);

    assert_eq!(
        hub.admit_effect("coord/raft/write", 4_500),
        molten_capability_authority_core::cadence::OperationalEffectDecision::Denied {
            grant_state: molten_capability_authority_core::cadence::OperationalGrantState::Active,
            reason: molten_capability_authority_core::cadence::OperationalEffectDenial::StartupProductionBoundDenial,
        }
    );
}
