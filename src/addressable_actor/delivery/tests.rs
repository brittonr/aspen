use super::*;
mod acknowledgement;
mod mailbox;
mod queued;
mod replay;

fn reference(label: &str) -> String {
    crate::codec::content_ref_from_bytes(label.as_bytes())
}

pub(super) fn time_profile() -> crate::fabric_time::AdmittedTimeProfile {
    use crate::fabric_time::*;
    let profile = AdmittedTimeProfile {
        profile_id: "actor-delivery-tests".to_string(),
        profile_ref: reference("actor-time-profile"),
        kind: TimeProfileKind::DeterministicSimulation,
        supported_domains: REQUIRED_TIME_DOMAINS.to_vec(),
        max_span_ticks: 1_000,
        max_uncertainty_ticks: 0,
        max_timers: MAX_REQUESTS as u64,
        max_runnables: MAX_REQUESTS as u64,
        max_entropy_request_bytes: 1,
        max_entropy_total_bytes: 1,
        max_scheduler_concurrency: 1,
        max_scheduler_queue_depth: MAX_REQUESTS as u64,
        fairness_bound_turns: Some(1_000),
        scheduler_policy: SchedulerPolicy {
            ordering: SchedulerOrdering::Fifo,
            replay: SchedulerReplayPolicy::Deterministic,
            overload: SchedulerOverloadPolicy::Reject,
        },
        evidence_mode: TimeEvidenceMode::SelectedSemanticBoundaries,
        non_claims: REQUIRED_TIME_NON_CLAIMS.to_vec(),
    };
    debug_assert!(!profile.profile_ref.is_empty());
    debug_assert!(!profile.supported_domains.is_empty());
    profile
}

fn policy() -> DispatchRule {
    DispatchRule {
        schema: DELIVERY_POLICY_SCHEMA.to_string(),
        policy_id: "actor-delivery-status".to_string(),
        visibility_lease_ticks: 10,
        maximum_attempts: 1,
        retry_base_backoff_ticks: 1,
        retry_maximum_backoff_ticks: 1,
        retry_backoff: DispatchBackoff::Fixed,
        ordering: DispatchOrdering::StrictFifo,
        dead_letter_queue_id: "actor-dead-letter".to_string(),
        dead_letter_retention_ticks: 10,
        ready_max_items: 1,
        in_flight_max_items: 1,
        retry_max_items: 1,
        dead_letter_max_items: 1,
        metadata_limit_bytes: 1,
        status_max_items: 1,
        completion_authority_ref: reference("complete"),
        expiry_authority_ref: reference("expire"),
        redrive_authority_ref: reference("redrive"),
        retention_authority_ref: reference("retain"),
        retryable_failure_classes: ["transient".to_string()].into_iter().collect(),
        poison_failure_classes: Default::default(),
        poison_item_handling: PoisonItemHandling::DeadLetter,
        non_claims: required_dispatch_non_claims(),
    }
}

fn mailbox_state(manifest: &DispatchManifest) -> DispatchLedger {
    let mut state = DispatchLedger::empty(
        "actor-queue",
        &manifest.policy_ref,
        molten_core::coordination_delivery::DispatchLedgerEpoch {
            service_generation: 1,
            consistency_epoch: 1,
        },
    );
    state.revision = 1;
    let item = DispatchItem {
        item_ref: reference("request"),
        content_ref: reference("payload"),
        metadata_ref: reference("metadata"),
        metadata_bytes: 1,
        enqueue_sequence: 1,
        policy_ref: manifest.policy_ref.clone(),
    };
    state.ready.insert(item.item_ref.clone(), ReadyDispatch {
        item: item.clone(),
        eligible_at_tick: 1,
        cycle: 1,
        attempts_in_cycle: 0,
    });
    let mut completed_item = item;
    completed_item.item_ref = reference("completed");
    completed_item.enqueue_sequence = 2;
    state.next_sequence = 3;
    state.completed.insert(reference("completed"), CompletedDispatch {
        item: completed_item,
        delivery_id: reference("terminal-delivery"),
        acknowledged_at_tick: 1,
        total_attempts: 1,
    });
    debug_assert_eq!(state.ready.len(), 1);
    debug_assert_eq!(state.completed.len(), 1);
    state
}

fn observed_request(manifest: &DispatchManifest, operation_id: &str, operation: DispatchOperation) -> DispatchCall {
    DispatchCall {
        schema: DELIVERY_REQUEST_SCHEMA.to_string(),
        queue_id: "actor-queue".to_string(),
        operation_id: reference(operation_id),
        actor_id: "counter".to_string(),
        service_generation: 1,
        consistency_epoch: 1,
        engine_epoch: 1,
        time_profile_ref: manifest.time_profile_ref.clone(),
        logical_tick: 2,
        currentness: DispatchCurrentness::Linearizable,
        authority_refs: vec![reference("authority")],
        policy_refs: vec![manifest.policy_ref.clone()],
        resource_refs: vec![reference("resources")],
        evidence_refs: vec![reference("native-commit")],
        operation,
    }
}
