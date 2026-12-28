//! Positive and negative tests for operational-grant-only hot rotation FSM transitions,
//! expired-grant zero-new-effect enforcement, and immediate revocation.
// r[verify molten.authority.zero_downtime_hot_renewal]

use std::collections::*;

use crate::cadence::*;
use crate::hot_rotation::*;

const GRANT_REF_1: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const GRANT_REF_2: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const SUBJECT_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const ISSUER_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const BINDING_GOOD: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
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

fn admitted_startup_decision() -> StartupProductionDecision {
    StartupProductionDecision::decide_once_at_startup(&StartupProductionDecisionInput {
        observed_source_binding_ref: BINDING_GOOD,
        committed_expected_binding_ref: BINDING_GOOD,
        committed_policy_ref: POLICY_REF,
        is_signed_source_verified: true,
    })
    .expect("admitted startup decision")
}

#[test]
fn active_and_renewal_warning_rotate_in_place_without_dropping_effects() {
    let grant = sample_grant();
    let policy = UcanHotRotationPolicy::default();
    let empty_revocations = BTreeSet::new();
    let window_start = grant.expires_at_secs - policy.rotation_lead_secs;
    let grant_set = ActiveOperationalGrantSet::initial(grant, admitted_startup_decision());

    let active_report = evaluate_operational_grant_fsm(&HotRotationEvalInput {
        grant: grant_set.active_grant(),
        policy: &policy,
        now_secs: window_start - 10,
        min_epoch: 3,
        revoked_refs: &empty_revocations,
        cluster_revocation_epoch: 8,
    });
    assert_eq!(active_report.state, OperationalGrantState::Active);
    assert!(active_report.is_new_effect_admitted);
    assert!(active_report.rotation_plan.is_none());

    let effect_ok = admit_operational_effect(&OperationalEffectAdmissionInput {
        grant_set: &grant_set,
        policy: &policy,
        requested_scope: "cluster:aspen/node:aspen1/raft",
        now_secs: window_start - 10,
        min_epoch: 3,
        revoked_refs: &empty_revocations,
        cluster_revocation_epoch: 8,
    });
    assert_eq!(effect_ok, OperationalEffectDecision::Admitted {
        grant_state: OperationalGrantState::Active,
        generation_epoch: 1,
        grant_epoch: 3,
    });

    let warn_report = evaluate_operational_grant_fsm(&HotRotationEvalInput {
        grant: grant_set.active_grant(),
        policy: &policy,
        now_secs: window_start,
        min_epoch: 3,
        revoked_refs: &empty_revocations,
        cluster_revocation_epoch: 9,
    });
    assert_eq!(warn_report.state, OperationalGrantState::RenewalWarning);
    assert!(warn_report.is_new_effect_admitted);
    let plan = warn_report.rotation_plan.expect("rotation plan");

    let rotated = apply_operational_grant_swap(HotRotationSwapInput {
        current: &grant_set,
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
    .expect("in-place swap");
    assert_eq!(rotated.generation_epoch(), 2);
    assert_eq!(rotated.active_grant().epoch, 4);
    assert_eq!(rotated.startup_decision(), grant_set.startup_decision());
}

#[test]
fn expired_and_revoked_operational_grants_admit_zero_new_protected_effects() {
    let grant = sample_grant();
    let policy = UcanHotRotationPolicy::default();
    let empty_revocations = BTreeSet::new();
    let grant_set = ActiveOperationalGrantSet::initial(grant.clone(), admitted_startup_decision());

    let expired_effect = admit_operational_effect(&OperationalEffectAdmissionInput {
        grant_set: &grant_set,
        policy: &policy,
        requested_scope: "cluster:aspen/node:aspen1",
        now_secs: grant.expires_at_secs,
        min_epoch: 3,
        revoked_refs: &empty_revocations,
        cluster_revocation_epoch: 9,
    });
    assert_eq!(expired_effect, OperationalEffectDecision::Denied {
        grant_state: OperationalGrantState::ExpiredNewOpsDenied,
        reason: OperationalEffectDenial::OperationalGrantExpired {
            expired_at_secs: grant.expires_at_secs,
            now_secs: grant.expires_at_secs,
        },
    });

    let mut revoked = BTreeSet::new();
    revoked.insert(String::from(GRANT_REF_1));
    let revoked_effect = admit_operational_effect(&OperationalEffectAdmissionInput {
        grant_set: &grant_set,
        policy: &policy,
        requested_scope: "cluster:aspen/node:aspen1",
        now_secs: grant.issued_at_secs + 60,
        min_epoch: 3,
        revoked_refs: &revoked,
        cluster_revocation_epoch: 10,
    });
    assert_eq!(revoked_effect, OperationalEffectDecision::Denied {
        grant_state: OperationalGrantState::Revoked,
        reason: OperationalEffectDenial::OperationalGrantRevoked {
            target_ref: String::from(GRANT_REF_1),
        },
    });

    let wrong_scope = admit_operational_effect(&OperationalEffectAdmissionInput {
        grant_set: &grant_set,
        policy: &policy,
        requested_scope: "cluster:aspen/node:aspen2",
        now_secs: grant.issued_at_secs + 60,
        min_epoch: 3,
        revoked_refs: &empty_revocations,
        cluster_revocation_epoch: 9,
    });
    assert_eq!(wrong_scope, OperationalEffectDecision::Denied {
        grant_state: OperationalGrantState::Active,
        reason: OperationalEffectDenial::ScopeMismatch,
    });
}
