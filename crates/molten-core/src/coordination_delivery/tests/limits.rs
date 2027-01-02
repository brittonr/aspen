use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.coordination_delivery.content_refs]
#[test]
fn metadata_bounds_and_worker_admission_fail_before_payload_effects() {
    let policy = policy();
    let manifest = manifest(&policy);
    let initial = state(&manifest);
    let mut oversized = enqueue_request(&manifest, EnqueueIds {
        operation_id: '1',
        item_ref: 'a',
    });
    if let DispatchOperation::Enqueue { metadata_bytes, .. } = &mut oversized.operation {
        *metadata_bytes = METADATA_BYTES + 1;
    }
    let denied = transition(&manifest, &policy, &initial, &oversized);
    assert_eq!(denied.issue, Some(DispatchError::MetadataLimitExceeded));

    let (_, _, claimed_state, token) = enqueue_and_claim();
    let active = claimed_state.in_flight.get(&token.item_ref).expect("active claim");
    let incomplete = plan_dispatch_worker_dispatch(active, &DispatchWorkerAdmission {
        content_verified: true,
        provenance_current: true,
        authority_current: false,
        policy_current: true,
        resource_admitted: true,
        execution_admitted: true,
        evidence_refs: vec![reference('1')],
    });
    assert!(!incomplete.admitted);
    assert!(!incomplete.external_effect_authorized);

    let complete = plan_dispatch_worker_dispatch(active, &DispatchWorkerAdmission {
        content_verified: true,
        provenance_current: true,
        authority_current: true,
        policy_current: true,
        resource_admitted: true,
        execution_admitted: true,
        evidence_refs: vec![reference('1')],
    });
    assert!(complete.admitted);
    assert!(!complete.external_effect_authorized);
    assert!(!complete.exact_once_claimed);
}

// r[verify molten.coordination_delivery.retry_dlq_policy]
#[test]
fn status_is_bounded_and_never_renders_payloads() {
    let (policy, manifest, claimed_state, token) = enqueue_and_claim();
    let resource_refs = vec![reference('7')];
    let evidence_refs = vec![reference('8')];
    let status = project_dispatch_phase(&claimed_state, &PhaseProjectionInput {
        policy: &policy,
        requested_max_items: STATUS_LIMIT,
        resource_refs: &resource_refs,
        evidence_refs: &evidence_refs,
    })
    .expect("status");
    assert_eq!(status.in_flight_count, 1);
    assert_eq!(status.retry_count, 0);
    assert_eq!(status.active_claims[0].delivery_id, token.delivery_id);
    assert_eq!(status.resource_refs, resource_refs);
    assert_eq!(status.evidence_refs, evidence_refs);
    assert!(!status.payloads_rendered);

    let nack = request(&manifest, '3', ACTOR_ID, INITIAL_TICK + 1, DispatchOperation::NegativeAcknowledge {
        token,
        failure_class: RETRYABLE_FAILURE.to_string(),
    });
    let retry = transition(&manifest, &policy, &claimed_state, &nack);
    let retry_status = project_dispatch_phase(&retry.next_state, &PhaseProjectionInput {
        policy: &policy,
        requested_max_items: STATUS_LIMIT,
        resource_refs: &resource_refs,
        evidence_refs: &evidence_refs,
    })
    .expect("retry status");
    assert_eq!(retry_status.retry_count, 1);
    assert_eq!(retry_status.failed_attempt_count, 1);
    assert_eq!(retry_status.maximum_attempts, MAX_ATTEMPTS);

    assert_eq!(
        project_dispatch_phase(&claimed_state, &PhaseProjectionInput {
            policy: &policy,
            requested_max_items: 0,
            resource_refs: &status.resource_refs,
            evidence_refs: &status.evidence_refs,
        },),
        Err(DispatchError::InvalidPolicy)
    );
}

// r[verify molten.coordination_delivery.final_validation]
#[test]
fn policy_drift_wall_clock_and_missing_port_fail_closed() {
    let mut invalid_policy = policy();
    invalid_policy.maximum_attempts = 0;
    assert!(validate_dispatch_rule(&invalid_policy).is_err());

    let valid_policy = policy();
    let mut invalid_manifest = manifest(&valid_policy);
    invalid_manifest.port_bindings.remove(PORT_DURABLE_STATE);
    assert!(validate_dispatch_manifest(&invalid_manifest, &valid_policy).is_err());

    let valid_manifest = manifest(&valid_policy);
    let initial = state(&valid_manifest);
    let request = enqueue_request(&valid_manifest, EnqueueIds {
        operation_id: '1',
        item_ref: 'a',
    });
    let mut wall_only = time_profile(&valid_manifest);
    wall_only.supported_domains = vec![crate::fabric_time::TimeDomain::WallClock];
    let denied = plan_dispatch_step(&DispatchStepInput {
        manifest: &valid_manifest,
        policy: &valid_policy,
        time_profile: &wall_only,
        state: &initial,
        request: &request,
    });
    assert_eq!(denied.issue, Some(DispatchError::LogicalTimeRequired));
    assert_eq!(denied.before_state_ref, denied.after_state_ref);
}
