//! Unit tests for in-place UCAN operational grant hot rotation.

use super::*;

const GRANT_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const SUBJECT_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const ISSUER_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";

fn sample_grant() -> UcanGrantState {
    UcanGrantState {
        grant_id: alloc::string::String::from("node-aspen1-op-e3"),
        grant_ref: alloc::string::String::from(GRANT_REF),
        subject_ref: alloc::string::String::from(SUBJECT_REF),
        issuer_ref: alloc::string::String::from(ISSUER_REF),
        scope: alloc::string::String::from("cluster:aspen/node:aspen1"),
        epoch: 3,
        issued_at_secs: 1_000,
        expires_at_secs: 1_000 + DEFAULT_OPERATIONAL_GRANT_TTL_SECS,
        revocation_epoch: 7,
        parent_grant_ref: None,
    }
}

#[derive(Clone, Copy)]
struct EvalWindow {
    now_secs: u64,
    min_epoch: u64,
}

fn eval_grant(
    grant: &UcanGrantState,
    window: EvalWindow,
    revoked_refs: &alloc::collections::BTreeSet<alloc::string::String>,
) -> UcanHotRotationDecision {
    let policy = UcanHotRotationPolicy::default();
    evaluate_hot_rotation(&HotRotationEvalInput {
        grant,
        policy: &policy,
        now_secs: window.now_secs,
        min_epoch: window.min_epoch,
        revoked_refs,
        cluster_revocation_epoch: 9,
    })
}

#[test]
fn hot_rotation_triggers_strictly_inside_renewal_window_and_refuses_revoked_or_expired() {
    let grant = sample_grant();
    let policy = UcanHotRotationPolicy::default();
    let empty_revocations = alloc::collections::BTreeSet::new();
    let window_start = grant.expires_at_secs - policy.rotation_lead_secs;

    // Before renewal window -> KeepCurrent.
    assert_eq!(
        eval_grant(
            &grant,
            EvalWindow {
                now_secs: window_start - 1,
                min_epoch: 3,
            },
            &empty_revocations
        ),
        UcanHotRotationDecision::KeepCurrent {
            remaining_secs: policy.rotation_lead_secs + 1,
            next_check_at_secs: window_start,
        }
    );

    // Strictly inside renewal window -> RotateInPlace with monotonic epoch & revocation continuity.
    match eval_grant(
        &grant,
        EvalWindow {
            now_secs: window_start,
            min_epoch: 3,
        },
        &empty_revocations,
    ) {
        UcanHotRotationDecision::RotateInPlace(plan) => {
            assert_eq!(plan.previous_grant_id, "node-aspen1-op-e3");
            assert_eq!(plan.next_grant_id, "node-aspen1-op-e4");
            assert_eq!(plan.next_epoch, 4);
            assert_eq!(plan.next_issued_at_secs, window_start);
            assert_eq!(plan.next_expires_at_secs, window_start + DEFAULT_OPERATIONAL_GRANT_TTL_SECS);
            assert_eq!(plan.carried_revocation_epoch, 9);
            assert!(plan.plan_digest_blake3.starts_with("blake3:"));
        }
        other => panic!("expected RotateInPlace, got {other:?}"),
    }

    // At or after expiry -> Denied(GrantExpired).
    assert_eq!(
        eval_grant(
            &grant,
            EvalWindow {
                now_secs: grant.expires_at_secs,
                min_epoch: 3,
            },
            &empty_revocations
        ),
        UcanHotRotationDecision::Denied(HotRotationDenial::GrantExpired {
            expired_at_secs: grant.expires_at_secs,
            now_secs: grant.expires_at_secs,
        })
    );

    // Revoked grant ref -> Denied(GrantRevoked) even inside renewal window.
    let mut revoked = alloc::collections::BTreeSet::new();
    revoked.insert(alloc::string::String::from(GRANT_REF));
    assert_eq!(
        eval_grant(
            &grant,
            EvalWindow {
                now_secs: window_start,
                min_epoch: 3,
            },
            &revoked
        ),
        UcanHotRotationDecision::Denied(HotRotationDenial::GrantRevoked {
            target_ref: alloc::string::String::from(GRANT_REF),
        })
    );

    // Epoch regression -> Denied(EpochRegression).
    assert_eq!(
        eval_grant(
            &grant,
            EvalWindow {
                now_secs: window_start,
                min_epoch: 4,
            },
            &empty_revocations
        ),
        UcanHotRotationDecision::Denied(HotRotationDenial::EpochRegression {
            grant_epoch: 3,
            min_epoch: 4,
        })
    );
}
