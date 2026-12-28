//! Startup committed-policy preservation and Hegel property tests for operational-grant hot
//! rotation FSM.
// r[verify molten.authority.zero_downtime_hot_renewal]

use std::collections::*;

use crate::cadence::*;
use crate::hot_rotation::*;

const GRANT_REF_1: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const GRANT_REF_2: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const SUBJECT_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const ISSUER_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const BINDING_GOOD: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
const BINDING_CHANGED: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";
const POLICY_REF: &str = "blake3:7777777777777777777777777777777777777777777777777777777777777777";

fn sample_grant() -> UcanGrantState {
    UcanGrantState {
        grant_id: String::from("node-aspen1-op-e3"),
        grant_ref: String::from(GRANT_REF_1),
        subject_ref: String::from(SUBJECT_REF),
        issuer_ref: String::from(ISSUER_REF),
        scope: String::from("cluster:aspen/node:aspen1"),
        epoch: 3,
        issued_at_secs: 1_000,
        expires_at_secs: 1_000 + DEFAULT_OPERATIONAL_GRANT_TTL_SECS,
        revocation_epoch: 7,
        parent_grant_ref: None,
    }
}

#[test]
fn hot_rotation_cannot_alter_changed_binding_startup_bound_denial() {
    let grant = sample_grant();
    let policy = UcanHotRotationPolicy::default();
    let empty_revocations = BTreeSet::new();
    let window_start = grant.expires_at_secs - policy.rotation_lead_secs;

    let bound_denial = StartupProductionDecision::decide_once_at_startup(&StartupProductionDecisionInput {
        observed_source_binding_ref: BINDING_CHANGED,
        committed_expected_binding_ref: BINDING_GOOD,
        committed_policy_ref: POLICY_REF,
        is_signed_source_verified: true,
    })
    .expect("bound denial decision");
    assert!(!bound_denial.is_admitted());
    assert!(matches!(bound_denial.outcome(), StartupProductionOutcome::BoundDenial { .. }));

    let initial = ActiveOperationalGrantSet::initial(grant, bound_denial.clone());
    let plan = evaluate_operational_grant_fsm(&HotRotationEvalInput {
        grant: initial.active_grant(),
        policy: &policy,
        now_secs: window_start,
        min_epoch: 3,
        revoked_refs: &empty_revocations,
        cluster_revocation_epoch: 9,
    })
    .rotation_plan
    .expect("plan");

    let rotated = apply_operational_grant_swap(HotRotationSwapInput {
        current: &initial,
        expected_plan: &plan,
        next_grant: UcanGrantState {
            grant_id: plan.next_grant_id.clone(),
            grant_ref: String::from(GRANT_REF_2),
            subject_ref: plan.subject_ref.clone(),
            issuer_ref: plan.issuer_ref.clone(),
            scope: plan.scope.clone(),
            epoch: plan.next_epoch,
            issued_at_secs: plan.next_issued_at_secs,
            expires_at_secs: plan.next_expires_at_secs,
            revocation_epoch: plan.carried_revocation_epoch,
            parent_grant_ref: None,
        },
        policy: &policy,
        now_secs: window_start,
        revoked_refs: &empty_revocations,
    })
    .expect("swap succeeds for operational grant");

    assert_eq!(rotated.startup_decision(), &bound_denial);
    assert!(!rotated.startup_decision().is_admitted());

    let decision = admit_operational_effect(&OperationalEffectAdmissionInput {
        grant_set: &rotated,
        policy: &policy,
        requested_scope: "cluster:aspen/node:aspen1",
        now_secs: window_start + 1,
        min_epoch: 4,
        revoked_refs: &empty_revocations,
        cluster_revocation_epoch: 9,
    });
    assert_eq!(decision, OperationalEffectDecision::Denied {
        grant_state: OperationalGrantState::Active,
        reason: OperationalEffectDenial::StartupProductionBoundDenial,
    });
}

#[hegel::test(test_cases = 64)]
fn operational_grant_fsm_never_admits_expired_or_revoked_effects(tc: hegel::TestCase) {
    let grant = sample_grant();
    let policy = UcanHotRotationPolicy::default();
    let now_secs = tc.draw(hegel::generators::integers::<u64>().min_value(1_000).max_value(200_000));
    let is_revoked = tc.draw(hegel::generators::booleans());
    let mut revoked_refs = BTreeSet::new();
    if is_revoked {
        revoked_refs.insert(grant.grant_ref.clone());
    }

    let report = evaluate_operational_grant_fsm(&HotRotationEvalInput {
        grant: &grant,
        policy: &policy,
        now_secs,
        min_epoch: grant.epoch,
        revoked_refs: &revoked_refs,
        cluster_revocation_epoch: grant.revocation_epoch,
    });

    if is_revoked {
        assert_eq!(report.state, OperationalGrantState::Revoked);
        assert!(!report.is_new_effect_admitted);
    } else if now_secs >= grant.expires_at_secs {
        assert_eq!(report.state, OperationalGrantState::ExpiredNewOpsDenied);
        assert!(!report.is_new_effect_admitted);
    } else if now_secs >= grant.expires_at_secs - policy.rotation_lead_secs {
        assert_eq!(report.state, OperationalGrantState::RenewalWarning);
        assert!(report.is_new_effect_admitted);
        assert!(report.rotation_plan.is_some());
    } else {
        assert_eq!(report.state, OperationalGrantState::Active);
        assert!(report.is_new_effect_admitted);
        assert!(report.rotation_plan.is_none());
    }
}
