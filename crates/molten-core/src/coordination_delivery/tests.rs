use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod idempotency;
mod limits;
mod recovery;

const SERVICE_GENERATION: u64 = 7;
const CONSISTENCY_EPOCH: u64 = 11;
const ENGINE_EPOCH: u64 = 13;
const INITIAL_TICK: u64 = 100;
const VISIBILITY_TICKS: u64 = 10;
const RETRY_TICKS: u64 = 5;
const RETENTION_TICKS: u64 = 20;
const CAPACITY: u32 = 8;
const METADATA_BYTES: u32 = 32;
const STATUS_LIMIT: u32 = CAPACITY;
const MAX_ATTEMPTS: u64 = 2;
const BLAKE3_HEX_LENGTH: usize = 64;
const CLEANUP_OFFSET_TICKS: u64 = 2;
const QUEUE_ID: &str = "queue:delivery";
const ACTOR_ID: &str = "consumer-a";
const OTHER_ACTOR_ID: &str = "consumer-b";
const RETRYABLE_FAILURE: &str = "transient";
const POISON_FAILURE: &str = "poison";

fn reference(hex: char) -> String {
    format!("blake3:{}", hex.to_string().repeat(BLAKE3_HEX_LENGTH))
}

fn policy() -> DispatchRule {
    DispatchRule {
        schema: DELIVERY_POLICY_SCHEMA.to_string(),
        policy_id: "delivery-policy-v1".to_string(),
        visibility_lease_ticks: VISIBILITY_TICKS,
        maximum_attempts: MAX_ATTEMPTS,
        retry_base_backoff_ticks: RETRY_TICKS,
        retry_maximum_backoff_ticks: RETRY_TICKS,
        retry_backoff: DispatchBackoff::Fixed,
        ordering: DispatchOrdering::StrictFifo,
        dead_letter_queue_id: "queue:delivery-dlq".to_string(),
        dead_letter_retention_ticks: RETENTION_TICKS,
        ready_max_items: CAPACITY,
        in_flight_max_items: CAPACITY,
        retry_max_items: CAPACITY,
        dead_letter_max_items: CAPACITY,
        metadata_limit_bytes: METADATA_BYTES,
        status_max_items: STATUS_LIMIT,
        completion_authority_ref: reference('a'),
        expiry_authority_ref: reference('b'),
        redrive_authority_ref: reference('c'),
        retention_authority_ref: reference('d'),
        retryable_failure_classes: [RETRYABLE_FAILURE.to_string()].into_iter().collect(),
        poison_failure_classes: [POISON_FAILURE.to_string()].into_iter().collect(),
        poison_item_handling: PoisonItemHandling::DeadLetter,
        non_claims: required_dispatch_non_claims(),
    }
}

fn manifest(policy: &DispatchRule) -> DispatchManifest {
    DispatchManifest {
        schema: DELIVERY_MANIFEST_SCHEMA.to_string(),
        extension_id: "coordination-delivery".to_string(),
        service_id: "coordination-delivery-local".to_string(),
        service_generation: SERVICE_GENERATION,
        implementation_ref: reference('e'),
        time_profile_ref: reference('f'),
        policy_ref: identify_dispatch_policy(policy),
        port_bindings: REQUIRED_DELIVERY_PORTS
            .into_iter()
            .enumerate()
            .map(|(index, port)| {
                let digits = ['1', '2', '3', '4', '5'];
                (port.to_string(), reference(digits[index]))
            })
            .collect(),
        non_claims: required_dispatch_non_claims(),
    }
}

fn time_profile(manifest: &DispatchManifest) -> crate::fabric_time::AdmittedTimeProfile {
    crate::fabric_time::AdmittedTimeProfile {
        profile_id: "delivery-logical-time".to_string(),
        profile_ref: manifest.time_profile_ref.clone(),
        kind: crate::fabric_time::TimeProfileKind::DeterministicSimulation,
        supported_domains: vec![crate::fabric_time::TimeDomain::Logical],
        max_span_ticks: MAX_DELIVERY_TICKS,
        max_uncertainty_ticks: 0,
        max_timers: u64::from(CAPACITY),
        max_runnables: u64::from(CAPACITY),
        max_entropy_request_bytes: 1,
        max_entropy_total_bytes: 1,
        max_scheduler_concurrency: u64::from(CAPACITY),
        max_scheduler_queue_depth: u64::from(CAPACITY),
        fairness_bound_turns: Some(MAX_DELIVERY_TICKS),
        scheduler_policy: crate::fabric_time::SchedulerPolicy {
            ordering: crate::fabric_time::SchedulerOrdering::Fifo,
            replay: crate::fabric_time::SchedulerReplayPolicy::Deterministic,
            overload: crate::fabric_time::SchedulerOverloadPolicy::Reject,
        },
        evidence_mode: crate::fabric_time::TimeEvidenceMode::SelectedSemanticBoundaries,
        non_claims: vec![
            crate::fabric_time::TimeNonClaim::NoGlobalTime,
            crate::fabric_time::TimeNonClaim::NoSynchronizedClocks,
            crate::fabric_time::TimeNonClaim::NoDistributedLeaseExclusivity,
            crate::fabric_time::TimeNonClaim::NoFairness,
            crate::fabric_time::TimeNonClaim::NoLiveness,
            crate::fabric_time::TimeNonClaim::NoSafeRetry,
            crate::fabric_time::TimeNonClaim::NoPartitionAbsence,
            crate::fabric_time::TimeNonClaim::NoRemoteDeadlineAgreement,
        ],
    }
}

fn state(manifest: &DispatchManifest) -> DispatchLedger {
    DispatchLedger::empty(QUEUE_ID, manifest.policy_ref.clone(), DispatchLedgerEpoch {
        service_generation: SERVICE_GENERATION,
        consistency_epoch: CONSISTENCY_EPOCH,
    })
}

fn request(
    manifest: &DispatchManifest,
    operation_id: char,
    actor_id: &str,
    logical_tick: u64,
    operation: DispatchOperation,
) -> DispatchCall {
    DispatchCall {
        schema: DELIVERY_REQUEST_SCHEMA.to_string(),
        queue_id: QUEUE_ID.to_string(),
        operation_id: reference(operation_id),
        actor_id: actor_id.to_string(),
        service_generation: SERVICE_GENERATION,
        consistency_epoch: CONSISTENCY_EPOCH,
        engine_epoch: ENGINE_EPOCH,
        time_profile_ref: manifest.time_profile_ref.clone(),
        logical_tick,
        currentness: DispatchCurrentness::Linearizable,
        authority_refs: vec![reference('6')],
        policy_refs: vec![manifest.policy_ref.clone()],
        resource_refs: vec![reference('7')],
        evidence_refs: vec![reference('8')],
        operation,
    }
}

struct EnqueueIds {
    operation_id: char,
    item_ref: char,
}

fn enqueue_request(manifest: &DispatchManifest, ids: EnqueueIds) -> DispatchCall {
    request(manifest, ids.operation_id, ACTOR_ID, INITIAL_TICK, DispatchOperation::Enqueue {
        item_ref: reference(ids.item_ref),
        content_ref: reference('9'),
        metadata_ref: reference('0'),
        metadata_bytes: METADATA_BYTES,
    })
}

fn transition(
    manifest: &DispatchManifest,
    policy: &DispatchRule,
    state: &DispatchLedger,
    request: &DispatchCall,
) -> DispatchTransition {
    let time = time_profile(manifest);
    plan_dispatch_step(&DispatchStepInput {
        manifest,
        policy,
        time_profile: &time,
        state,
        request,
    })
}

fn enqueue_and_claim() -> (DispatchRule, DispatchManifest, DispatchLedger, DispatchToken) {
    let policy = policy();
    let manifest = manifest(&policy);
    let initial = state(&manifest);
    let enqueued = transition(
        &manifest,
        &policy,
        &initial,
        &enqueue_request(&manifest, EnqueueIds {
            operation_id: '1',
            item_ref: 'a',
        }),
    );
    assert_eq!(enqueued.decision, DispatchDecisionKind::Applied);
    let claim = request(&manifest, '2', ACTOR_ID, INITIAL_TICK, DispatchOperation::Claim);
    let claimed = transition(&manifest, &policy, &enqueued.next_state, &claim);
    assert_eq!(claimed.kind, DispatchTransitionKind::Claimed);
    let token = claimed.token.clone().expect("claim token");
    (policy, manifest, claimed.next_state, token)
}

// r[verify molten.coordination_delivery.versioned_extension]
#[test]
fn policy_manifest_and_state_have_stable_exact_identities() {
    let policy = policy();
    let manifest = manifest(&policy);
    let state = state(&manifest);
    assert_eq!(validate_dispatch_rule(&policy), Ok(()));
    assert_eq!(validate_dispatch_manifest(&manifest, &policy), Ok(()));
    assert_eq!(validate_dispatch_state(&state, &manifest, &policy), Ok(()));
    assert_eq!(
        identify_dispatch_policy(&policy),
        "blake3:05be03f3c3a2af25a8ba2f4f603b205b8105abdc15c61b4438518370b5e09d8a"
    );
    let (policy_copy, manifest_copy, state_copy) = (policy.clone(), manifest.clone(), state.clone());
    assert_eq!(identify_dispatch_policy(&policy), identify_dispatch_policy(&policy_copy));
    assert_eq!(identify_dispatch_manifest(&manifest), identify_dispatch_manifest(&manifest_copy));
    assert_eq!(identify_dispatch_state(&state), identify_dispatch_state(&state_copy));
}

// r[verify molten.coordination_delivery.claim_lease]
// r[verify molten.coordination_delivery.fenced_completion]
#[test]
fn enqueue_claim_and_ack_form_a_fenced_logical_lease() {
    let (policy, manifest, claimed_state, token) = enqueue_and_claim();
    assert_eq!(token.visibility_deadline_tick, INITIAL_TICK + VISIBILITY_TICKS);
    assert_eq!(token.token_ref, identify_dispatch_token(&token));
    let ack =
        request(&manifest, '3', ACTOR_ID, INITIAL_TICK + 1, DispatchOperation::Acknowledge { token: token.clone() });
    let acknowledged = transition(&manifest, &policy, &claimed_state, &ack);
    assert_eq!(acknowledged.decision, DispatchDecisionKind::Applied);
    assert_eq!(acknowledged.kind, DispatchTransitionKind::Acknowledged);
    assert!(acknowledged.next_state.in_flight.is_empty());
    assert!(acknowledged.next_state.completed.contains_key(&token.item_ref));
    assert!(!acknowledged.external_effect_exactly_once);
}

// r[verify molten.coordination_delivery.fenced_completion]
#[test]
fn stale_currentness_wrong_owner_and_expired_ack_preserve_state() {
    let (policy, manifest, claimed_state, token) = enqueue_and_claim();
    let before = identify_dispatch_state(&claimed_state);

    let mut stale =
        request(&manifest, '3', ACTOR_ID, INITIAL_TICK + 1, DispatchOperation::Acknowledge { token: token.clone() });
    stale.currentness = DispatchCurrentness::LocalStale;
    let denied = transition(&manifest, &policy, &claimed_state, &stale);
    assert_eq!(denied.issue, Some(DispatchError::CurrentnessRequired));
    assert_eq!(denied.after_state_ref, before);

    let wrong_owner = request(&manifest, '4', OTHER_ACTOR_ID, INITIAL_TICK + 1, DispatchOperation::Acknowledge {
        token: token.clone(),
    });
    let denied = transition(&manifest, &policy, &claimed_state, &wrong_owner);
    assert_eq!(denied.issue, Some(DispatchError::WrongOwner));
    assert_eq!(denied.after_state_ref, before);

    let expired =
        request(&manifest, '5', ACTOR_ID, token.visibility_deadline_tick, DispatchOperation::Acknowledge { token });
    let denied = transition(&manifest, &policy, &claimed_state, &expired);
    assert_eq!(denied.issue, Some(DispatchError::LeaseExpired));
    assert_eq!(denied.after_state_ref, before);
}

// r[verify molten.coordination_delivery.fenced_completion]
#[test]
fn delegated_completion_needs_the_exact_policy_authority() {
    let (policy, manifest, claimed_state, token) = enqueue_and_claim();
    let mut delegated =
        request(&manifest, '3', OTHER_ACTOR_ID, INITIAL_TICK + 1, DispatchOperation::Acknowledge { token });
    delegated.authority_refs.push(policy.completion_authority_ref.clone());
    let acknowledged = transition(&manifest, &policy, &claimed_state, &delegated);
    assert_eq!(acknowledged.kind, DispatchTransitionKind::Acknowledged);
}
