//! The shell's binding of the `molten-resources-core` kernel.
//!
//! The kernel decides; this module keeps the root `supplies` API (`crate::error::Result`) by
//! converting each typed kernel refusal into the `Failure` the module produced before extraction:
//! every refusal stays `InvalidHarness` with its exact text, and a non-canonical content ref keeps
//! the nested ref-validation failure text.

use molten_resources_core::error::ResourceError;
use molten_resources_core::placement;
use molten_resources_core::placement::PlacementDecision;
use molten_resources_core::placement::PlacementRequest;
use molten_resources_core::placement::Taint;
use molten_resources_core::placement::TaintEffect;
use molten_resources_core::placement::Toleration;
use molten_resources_core::reconcile;
use molten_resources_core::reconcile::ReconcileInput;
use molten_resources_core::reconcile::ReconcilePlan;
use molten_resources_core::reconcile::WorkQueueDecision;
use molten_resources_core::reconcile::WorkQueueItem;
use molten_resources_core::records;
use molten_resources_core::records::DeletionDecision;
use molten_resources_core::records::DeletionGateInput;
use molten_resources_core::records::ResourceMetadata;
use molten_resources_core::records::ResourceRecord;
use molten_resources_core::records::StatusCondition;
use molten_resources_core::watch;
use molten_resources_core::watch::RevisionCursor;
use molten_resources_core::watch::WatchEvent;
use molten_resources_core::watch::WatchSelector;

use crate::error::Failure;
use crate::error::Result;

/// Convert a kernel refusal into the shell's `Failure` without losing its class or text.
pub fn resources_failure(error: ResourceError) -> Failure {
    match error {
        ResourceError::ContentRef {
            field,
            reference,
            issue,
        } => Failure::invalid_harness(format!(
            "expected canonical content ref for {field}, got {reference}: {}",
            Failure::invalid_harness(format!("{issue}, got {reference}"))
        )),
        other => Failure::invalid_harness(other.to_string()),
    }
}

/// Validate the identity and metadata of a canonical resource record.
pub fn validate_resource_record(resource: &ResourceRecord) -> Result<ResourceRecord> {
    records::validate_resource_record(resource).map_err(resources_failure)
}

/// Validate resource metadata bounds and label/annotation shapes.
pub fn validate_metadata(metadata: &ResourceMetadata) -> Result<()> {
    records::validate_metadata(metadata).map_err(resources_failure)
}

/// Validate a status condition against the current resource generation.
pub fn validate_status_condition(condition: &StatusCondition, current_generation: u64) -> Result<()> {
    records::validate_status_condition(condition, current_generation).map_err(resources_failure)
}

/// Evaluate deletion eligibility from owner refs, finalizers, pins, retention, and authority.
pub fn evaluate_deletion_gate(input: &DeletionGateInput) -> Result<DeletionDecision> {
    records::evaluate_deletion_gate(input).map_err(resources_failure)
}

pub(super) fn validate_scoped_name(name: &str) -> Result<()> {
    records::validate_scoped_name(name).map_err(resources_failure)
}

/// Validate an ordered sequence of watch events.
pub fn validate_watch_events(events: &[WatchEvent]) -> Result<Vec<String>> {
    watch::validate_watch_events(events).map_err(resources_failure)
}

/// Validate that a cursor is not stale (too far behind).
pub fn validate_cursor_freshness(resume_cursor: RevisionCursor, retained_window_start: RevisionCursor) -> Result<()> {
    watch::validate_cursor_freshness(resume_cursor, retained_window_start).map_err(resources_failure)
}

/// Validate a watch selector against observer authority.
pub fn validate_selector_authority(
    selector: &WatchSelector,
    has_cross_scope_authority: bool,
    has_label_authority: &[String],
) -> Result<()> {
    watch::validate_selector_authority(selector, has_cross_scope_authority, has_label_authority)
        .map_err(resources_failure)
}

/// Evaluate whether a placement request fits within capacity.
pub fn evaluate_placement_fit(request: &PlacementRequest) -> Result<PlacementDecision> {
    placement::evaluate_placement_fit(request).map_err(resources_failure)
}

/// Evaluate taint/toleration matching.
pub fn evaluate_taint_toleration_match(taints: &[Taint], tolerations: &[Toleration]) -> Result<Vec<TaintEffect>> {
    placement::evaluate_taint_toleration_match(taints, tolerations).map_err(resources_failure)
}

/// Evaluate a reconcile loop for a resource.
pub fn evaluate_reconcile(input: &ReconcileInput) -> Result<ReconcilePlan> {
    reconcile::evaluate_reconcile(input).map_err(resources_failure)
}

/// Coalesce multiple events for the same resource generation into one queue item.
pub fn coalesce_work_queue_item(resource_ref: &str, generation: u64, events: &[String]) -> Result<WorkQueueDecision> {
    reconcile::coalesce_work_queue_item(resource_ref, generation, events).map_err(resources_failure)
}

/// Schedule a retry for a work queue item with bounded backoff.
pub fn schedule_retry(item: &WorkQueueItem, backoff_profile: &str, attempt: u64) -> Result<WorkQueueDecision> {
    reconcile::schedule_retry(item, backoff_profile, attempt).map_err(resources_failure)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record_with_resource_ref(resource_ref: &str, generation: u64) -> ResourceRecord {
        let reference = crate::preserves_rail::content_ref_from_bytes(b"resource");
        ResourceRecord {
            resource_type: "molten.test.service.v1".to_string(),
            resource_ref: resource_ref.to_string(),
            scope_ref: reference.clone(),
            name: "my-service".to_string(),
            generation,
            desired_ref: reference,
            observed_ref: None,
            metadata: ResourceMetadata {
                labels: std::collections::BTreeMap::new(),
                annotations: std::collections::BTreeMap::new(),
                owner_refs: Vec::new(),
                finalizers: Vec::new(),
                evidence_refs: Vec::new(),
            },
            evidence_refs: Vec::new(),
        }
    }

    // r[verify molten.resources.no_std_retention_and_resources_kernels]
    #[test]
    fn kernel_content_ref_refusal_keeps_the_nested_failure_text() {
        let error = validate_resource_record(&record_with_resource_ref("not-a-ref", 1)).expect_err("bad ref");
        assert!(matches!(error, Failure::InvalidHarness(_)));
        assert_eq!(
            error.to_string(),
            "invalid harness artifact: expected canonical content ref for resource ref, got not-a-ref: invalid \
             harness artifact: content ref must start with blake3:, got not-a-ref"
        );
    }

    // r[verify molten.resources.no_std_retention_and_resources_kernels]
    #[test]
    fn kernel_refusals_stay_invalid_harness_and_admissions_pass_through() {
        let reference = crate::preserves_rail::content_ref_from_bytes(b"resource");
        let admitted = record_with_resource_ref(&reference, 1);
        assert_eq!(validate_resource_record(&admitted).expect("admitted record"), admitted);
        let error = validate_resource_record(&record_with_resource_ref(&reference, 0)).expect_err("zero generation");
        assert!(matches!(error, Failure::InvalidHarness(_)));
        assert_eq!(error.to_string(), "invalid harness artifact: resource generation must be at least 1");
    }
}
