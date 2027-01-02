#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod framing;

use super::*;

const POLICY_IDENTITY_DOMAIN: &str = "onixresearch.molten.coordination-delivery-policy.v1";
const MANIFEST_IDENTITY_DOMAIN: &str = "onixresearch.molten.coordination-delivery-manifest.v1";
const REQUEST_IDENTITY_DOMAIN: &str = "onixresearch.molten.coordination-delivery-request.v1";
const TOKEN_IDENTITY_DOMAIN: &str = "onixresearch.molten.coordination-delivery-token.v1";
const STATE_IDENTITY_DOMAIN: &str = "onixresearch.molten.coordination-delivery-state.v1";
const OPERATION_IDENTITY_DOMAIN: &str = "onixresearch.molten.coordination-delivery-operation.v1";
const TIMER_IDENTITY_DOMAIN: &str = "onixresearch.molten.coordination-delivery-timer.v1";

#[must_use]
pub fn identify_dispatch_policy(policy: &DispatchRule) -> String {
    let mut framed = crate::shared::FramedHasher::new(POLICY_IDENTITY_DOMAIN);
    framed.field("schema").text(&policy.schema);
    framed.field("policy-id").text(&policy.policy_id);
    framed.number("visibility-timeout", policy.visibility_lease_ticks);
    framed.number("maximum-attempts", policy.maximum_attempts);
    framed.number("retry-base-delay", policy.retry_base_backoff_ticks);
    framed.number("retry-maximum-delay", policy.retry_maximum_backoff_ticks);
    framed.field("retry-backoff").text(policy.retry_backoff.as_str());
    framed.field("ordering").text(policy.ordering.as_str());
    framed.field("dead-letter-queue").text(&policy.dead_letter_queue_id);
    framed.number("dead-letter-retention", policy.dead_letter_retention_ticks);
    framed.number("ready-capacity", u64::from(policy.ready_max_items));
    framed.number("in-flight-capacity", u64::from(policy.in_flight_max_items));
    framed.number("retry-capacity", u64::from(policy.retry_max_items));
    framed.number("dead-letter-capacity", u64::from(policy.dead_letter_max_items));
    framed.number("metadata-byte-limit", u64::from(policy.metadata_limit_bytes));
    framed.number("status-item-limit", u64::from(policy.status_max_items));
    framed.field("completion-authority").text(&policy.completion_authority_ref);
    framed.field("expiry-authority").text(&policy.expiry_authority_ref);
    framed.field("redrive-authority").text(&policy.redrive_authority_ref);
    framed.field("retention-authority").text(&policy.retention_authority_ref);
    for failure in &policy.retryable_failure_classes {
        framed.field("retryable-failure").text(failure);
    }
    for failure in &policy.poison_failure_classes {
        framed.field("poison-failure").text(failure);
    }
    framed.field("poison-handling").text(policy.poison_item_handling.as_str());
    for non_claim in &policy.non_claims {
        framed.field("non-claim").text(non_claim);
    }
    let digest = framed.finish();
    debug_assert!(!digest.is_empty());
    debug_assert!(digest.starts_with("blake3:"));
    digest
}

#[must_use]
pub fn identify_dispatch_manifest(manifest: &DispatchManifest) -> String {
    let mut framed = crate::shared::FramedHasher::new(MANIFEST_IDENTITY_DOMAIN);
    framed.field("schema").text(&manifest.schema);
    framed.field("extension-id").text(&manifest.extension_id);
    framed.field("service-id").text(&manifest.service_id);
    framed.number("service-generation", manifest.service_generation);
    framed.field("implementation-ref").text(&manifest.implementation_ref);
    framed.field("time-profile-ref").text(&manifest.time_profile_ref);
    framed.field("policy-ref").text(&manifest.policy_ref);
    for (port, binding) in &manifest.port_bindings {
        framed.field("port").text(port);
        framed.field("binding").text(binding);
    }
    for non_claim in &manifest.non_claims {
        framed.field("non-claim").text(non_claim);
    }
    framed.finish()
}

#[must_use]
pub fn identify_dispatch_request(request: &DispatchCall) -> String {
    let mut framed = crate::shared::FramedHasher::new(REQUEST_IDENTITY_DOMAIN);
    framed.field("schema").text(&request.schema);
    framed.field("queue-id").text(&request.queue_id);
    framed.field("operation-id").text(&request.operation_id);
    framed.field("actor-id").text(&request.actor_id);
    framed.number("service-generation", request.service_generation);
    framed.number("consistency-epoch", request.consistency_epoch);
    framed.number("engine-epoch", request.engine_epoch);
    framed.field("time-profile-ref").text(&request.time_profile_ref);
    framed.number("logical-tick", request.logical_tick);
    framed.field("currentness").text(request.currentness.as_str());
    for reference in &request.authority_refs {
        framed.field("authority-ref").text(reference);
    }
    for reference in &request.policy_refs {
        framed.field("policy-ref").text(reference);
    }
    for reference in &request.resource_refs {
        framed.field("resource-ref").text(reference);
    }
    for reference in &request.evidence_refs {
        framed.field("evidence-ref").text(reference);
    }
    let digest = hash_operation(framed, &request.operation).finish();
    debug_assert!(!digest.is_empty());
    debug_assert!(digest.starts_with("blake3:"));
    digest
}

#[must_use]
pub fn identify_dispatch_token(token: &DispatchToken) -> String {
    let framed = crate::shared::FramedHasher::new(TOKEN_IDENTITY_DOMAIN);
    hash_token_fields(framed, token, false).finish()
}

#[must_use]
pub fn identify_dispatch_state(state: &DispatchLedger) -> String {
    let mut framed = crate::shared::FramedHasher::new(STATE_IDENTITY_DOMAIN);
    framed.field("schema").text(&state.schema);
    framed.field("queue-id").text(&state.queue_id);
    framed.field("policy-ref").text(&state.policy_ref);
    framed.number("service-generation", state.service_generation);
    framed.number("consistency-epoch", state.consistency_epoch);
    framed.number("revision", state.revision);
    framed.number("next-sequence", state.next_sequence);
    framed.number("next-fencing-token", state.next_fencing_token);
    for (item_ref, ready) in &state.ready {
        framed.field("ready-key").text(item_ref);
        framed = hash_ready(framed, ready);
    }
    for (item_ref, active) in &state.in_flight {
        framed.field("in-flight-key").text(item_ref);
        framed = hash_item(framed, &active.item);
        framed = hash_token_fields(framed, &active.token, true);
    }
    for (item_ref, dead_letter) in &state.dead_letter {
        framed.field("dead-letter-key").text(item_ref);
        framed = hash_item(framed, &dead_letter.item);
        framed.number("dead-letter-entered-at", dead_letter.entered_at_tick);
        framed.number("dead-letter-cycle", u64::from(dead_letter.cycle));
        framed.number("dead-letter-cycle-attempts", dead_letter.attempts_in_cycle);
        framed.number("dead-letter-total-attempts", dead_letter.total_attempts);
        framed.field("dead-letter-reason").text(&dead_letter.reason);
    }
    for (item_ref, completed) in &state.completed {
        framed.field("completed-key").text(item_ref);
        framed = hash_item(framed, &completed.item);
        framed.field("completed-delivery-id").text(&completed.delivery_id);
        framed.number("completed-at", completed.acknowledged_at_tick);
        framed.number("completed-total-attempts", completed.total_attempts);
    }
    for (item_ref, attempts) in &state.attempts {
        framed.field("attempt-key").text(item_ref);
        for attempt in attempts {
            framed = hash_attempt(framed, attempt);
        }
    }
    for (operation_id, operation) in &state.operations {
        framed.field("operation-id").text(operation_id);
        framed.field("operation-request-ref").text(&operation.request_ref);
        framed.field("operation-ref").text(&operation.operation_ref);
        framed.field("operation-kind").text(&operation.operation_kind);
        framed.optional_text("operation-item-ref", operation.item_ref.as_deref());
        framed.optional_text("operation-token-ref", operation.token_ref.as_deref());
    }
    let digest = framed.finish();
    debug_assert!(!digest.is_empty());
    debug_assert!(digest.starts_with("blake3:"));
    digest
}

#[derive(Clone, Copy, Debug)]
pub struct AppliedOperationInput<'a> {
    pub request_ref: &'a str,
    pub operation_kind: &'a str,
    pub item_ref: Option<&'a str>,
    pub token_ref: Option<&'a str>,
}

#[must_use]
pub fn identify_applied_operation(input: AppliedOperationInput<'_>) -> String {
    let mut framed = crate::shared::FramedHasher::new(OPERATION_IDENTITY_DOMAIN);
    framed.field("request-ref").text(input.request_ref);
    framed.field("operation-kind").text(input.operation_kind);
    framed.optional_text("item-ref", input.item_ref);
    framed.optional_text("token-ref", input.token_ref);
    framed.finish()
}

#[derive(Clone, Copy, Debug)]
pub struct TimerDigestInput<'a> {
    pub kind: DispatchTimerIntentKind,
    pub item_ref: &'a str,
    pub delivery_id: Option<&'a str>,
    pub deadline_tick: u64,
    pub service_generation: u64,
    pub consistency_epoch: u64,
}

#[must_use]
pub fn identify_dispatch_timer(input: TimerDigestInput<'_>) -> String {
    let mut framed = crate::shared::FramedHasher::new(TIMER_IDENTITY_DOMAIN);
    framed.field("kind").text(input.kind.as_str());
    framed.field("item-ref").text(input.item_ref);
    framed.optional_text("delivery-id", input.delivery_id);
    framed.number("deadline-tick", input.deadline_tick);
    framed.number("service-generation", input.service_generation);
    framed.number("consistency-epoch", input.consistency_epoch);
    framed.finish()
}

fn hash_operation(
    mut framed: crate::shared::FramedHasher,
    operation: &DispatchOperation,
) -> crate::shared::FramedHasher {
    debug_assert!(!operation.kind().is_empty());
    framed.field("operation-kind").text(operation.kind());
    match operation {
        DispatchOperation::Enqueue {
            item_ref,
            content_ref,
            metadata_ref,
            metadata_bytes,
        } => {
            framed.field("item-ref").text(item_ref);
            framed.field("content-ref").text(content_ref);
            framed.field("metadata-ref").text(metadata_ref);
            framed.number("metadata-bytes", u64::from(*metadata_bytes));
        }
        DispatchOperation::Claim => {}
        DispatchOperation::Acknowledge { token }
        | DispatchOperation::ExtendLease { token }
        | DispatchOperation::ExpireLease { token } => return hash_token_fields(framed, token, true),
        DispatchOperation::NegativeAcknowledge { token, failure_class } => {
            framed = hash_token_fields(framed, token, true);
            framed.field("failure-class").text(failure_class);
        }
        DispatchOperation::Redrive { item_ref } => framed.field("item-ref").text(item_ref),
        DispatchOperation::CleanupDeadLetter { through_tick } => {
            framed.number("through-tick", *through_tick);
        }
    }
    debug_assert!(!matches!(
        operation,
        DispatchOperation::Acknowledge { .. }
            | DispatchOperation::ExtendLease { .. }
            | DispatchOperation::ExpireLease { .. }
    ));
    framed
}

fn hash_ready(mut framed: crate::shared::FramedHasher, ready: &ReadyDispatch) -> crate::shared::FramedHasher {
    framed = hash_item(framed, &ready.item);
    framed.number("ready-eligible-at", ready.eligible_at_tick);
    framed.number("ready-cycle", u64::from(ready.cycle));
    framed.number("ready-attempts", ready.attempts_in_cycle);
    framed
}

fn hash_item(mut framed: crate::shared::FramedHasher, item: &DispatchItem) -> crate::shared::FramedHasher {
    framed.field("item-ref").text(&item.item_ref);
    framed.field("content-ref").text(&item.content_ref);
    framed.field("metadata-ref").text(&item.metadata_ref);
    framed.number("metadata-bytes", u64::from(item.metadata_bytes));
    framed.number("enqueue-sequence", item.enqueue_sequence);
    framed.field("item-policy-ref").text(&item.policy_ref);
    framed
}

fn hash_token_fields(
    mut framed: crate::shared::FramedHasher,
    token: &DispatchToken,
    include_token_ref: bool,
) -> crate::shared::FramedHasher {
    if include_token_ref {
        framed.field("token-ref").text(&token.token_ref);
    }
    framed.field("delivery-id").text(&token.delivery_id);
    framed.field("token-queue-id").text(&token.queue_id);
    framed.field("token-item-ref").text(&token.item_ref);
    framed.field("consumer-id").text(&token.consumer_id);
    framed.number("attempt", token.attempt);
    framed.number("cycle", u64::from(token.cycle));
    framed.number("fencing-token", token.fencing_token);
    framed.number("claimed-at", token.claimed_at_tick);
    framed.number("visibility-deadline", token.visibility_deadline_tick);
    framed.number("token-consistency-epoch", token.consistency_epoch);
    framed.number("token-service-generation", token.service_generation);
    framed.field("token-policy-ref").text(&token.policy_ref);
    framed
}

fn hash_attempt(mut framed: crate::shared::FramedHasher, attempt: &DispatchAttempt) -> crate::shared::FramedHasher {
    framed.field("attempt-delivery-id").text(&attempt.delivery_id);
    framed.field("attempt-item-ref").text(&attempt.item_ref);
    framed.field("attempt-consumer-id").text(&attempt.consumer_id);
    framed.number("attempt-number", attempt.attempt);
    framed.number("attempt-cycle", u64::from(attempt.cycle));
    framed.field("attempt-outcome").text(&attempt.outcome);
    framed.field("attempt-operation-id").text(&attempt.operation_id);
    framed.number("attempt-observed-at", attempt.observed_at_tick);
    framed
}
