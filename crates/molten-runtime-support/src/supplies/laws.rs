//! The shell's binding of the `molten-resources-core` record, informer, placement, and reconcile
//! laws: each keeps the `molten_node_host::error::Result` signature and converts a kernel refusal
//! with `Failure::from_kernel`, so its class (`InvalidHarness`) and exact text are unchanged.

use molten_resources_core::controllers::*;
use molten_resources_core::informers::*;
use molten_resources_core::records::*;
use molten_resources_core::scheduling::*;

type Failure = molten_node_host::error::Failure;
type Result<T, E = Failure> = std::result::Result<T, E>;

/// Validate the identity and metadata of a canonical resource record.
pub fn validate_resource_record(resource: &ResourceRecord) -> Result<ResourceRecord> {
    molten_resources_core::records::validate_resource_record(resource).map_err(Failure::from_kernel)
}

/// Validate resource metadata bounds and label/annotation shapes.
pub fn validate_metadata(metadata: &ResourceMetadata) -> Result<()> {
    molten_resources_core::records::validate_metadata(metadata).map_err(Failure::from_kernel)
}

/// Validate resource identity fields (`ResourceIdentity::validate` in the `Failure` form).
pub fn validate_resource_identity(identity: &ResourceIdentity) -> Result<()> {
    identity.validate().map_err(Failure::from_kernel)
}

/// Validate a scoped resource name: non-empty, bounded, lowercase ASCII, digits, `-` and `.`.
pub fn validate_scoped_name(name: &str) -> Result<()> {
    molten_resources_core::records::validate_scoped_name(name).map_err(Failure::from_kernel)
}

/// Validate a status condition against the current resource generation.
pub fn validate_status_condition(condition: &StatusCondition, current_generation: u64) -> Result<()> {
    molten_resources_core::records::validate_status_condition(condition, current_generation)
        .map_err(Failure::from_kernel)
}

/// Evaluate deletion eligibility from owner refs, finalizers, pins, retention, and authority.
pub fn evaluate_deletion_gate(input: &DeletionGateInput) -> Result<DeletionDecision> {
    molten_resources_core::records::evaluate_deletion_gate(input).map_err(Failure::from_kernel)
}

/// Validate an ordered sequence of watch events.
pub fn validate_watch_events(events: &[WatchEvent]) -> Result<Vec<String>> {
    molten_resources_core::informers::validate_watch_events(events).map_err(Failure::from_kernel)
}

/// Validate that a cursor is not stale (too far behind).
pub fn validate_cursor_freshness(resume_cursor: RevisionCursor, retained_window_start: RevisionCursor) -> Result<()> {
    molten_resources_core::informers::validate_cursor_freshness(resume_cursor, retained_window_start)
        .map_err(Failure::from_kernel)
}

/// Validate a watch selector against observer authority.
pub fn validate_selector_authority(
    selector: &WatchSelector,
    has_cross_scope_authority: bool,
    has_label_authority: &[String],
) -> Result<()> {
    molten_resources_core::informers::validate_selector_authority(
        selector,
        has_cross_scope_authority,
        has_label_authority,
    )
    .map_err(Failure::from_kernel)
}

/// Evaluate whether a placement request fits within capacity.
pub fn evaluate_placement_fit(request: &PlacementRequest) -> Result<PlacementDecision> {
    molten_resources_core::scheduling::evaluate_placement_fit(request).map_err(Failure::from_kernel)
}

/// Evaluate taint/toleration matching.
pub fn evaluate_taint_toleration_match(taints: &[Taint], tolerations: &[Toleration]) -> Result<Vec<TaintEffect>> {
    molten_resources_core::scheduling::evaluate_taint_toleration_match(taints, tolerations)
        .map_err(Failure::from_kernel)
}

/// Evaluate a reconcile loop for a resource.
pub fn evaluate_reconcile(input: &ReconcileInput) -> Result<ReconcilePlan> {
    molten_resources_core::controllers::evaluate_reconcile(input).map_err(Failure::from_kernel)
}

/// Coalesce multiple events for the same resource generation into one queue item.
pub fn coalesce_work_queue_item(resource_ref: &str, generation: u64, events: &[String]) -> Result<WorkQueueDecision> {
    molten_resources_core::controllers::coalesce_work_queue_item(resource_ref, generation, events)
        .map_err(Failure::from_kernel)
}

/// Schedule a retry for a work queue item with bounded backoff.
pub fn schedule_retry(item: &WorkQueueItem, backoff_profile: &str, attempt: u64) -> Result<WorkQueueDecision> {
    molten_resources_core::controllers::schedule_retry(item, backoff_profile, attempt).map_err(Failure::from_kernel)
}
