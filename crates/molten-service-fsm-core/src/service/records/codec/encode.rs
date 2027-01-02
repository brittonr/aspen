//! The `*_value` builders: validate an input, then encode its canonical record.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::super::checks::*;
use super::super::inputs::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `<label "text">`.
fn text_field(label: molten_preserves_core::view::FieldLabel<'_>, text: &str) -> PackedValue {
    record(label.as_str(), vec![string(text)])
}

/// `<label ["..." ...]>`: service ids, references or diagnostics, written as given.
fn refs_field(label: &str, values: &[String]) -> PackedValue {
    record(label, vec![refs_sequence(values)])
}

fn optional_ref_field(label: &str, reference: Option<&str>) -> PackedValue {
    record(label, vec![optional_ref_value(reference)])
}

fn u64_field(label: &str, value: u64) -> PackedValue {
    record(label, vec![u64_value(value)])
}

// r[impl molten.sam_service_records_ledger.spec.explicit_boundaries]
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn unit_manifest_value(input: &UnitManifestInput) -> Result<PackedValue> {
    validate_manifest_input(input)?;
    debug_assert!(!input.service_id.is_empty());
    debug_assert!(!input.owner_authority_ref.is_empty());
    let label = molten_preserves_core::view::FieldLabel;
    Ok(record("service-manifest-v1", vec![
        string(SERVICE_MANIFEST_SCHEMA),
        text_field(label("service-id"), &input.service_id),
        text_field(label("owner"), &input.owner_authority_ref),
        text_field(label("target"), &input.target_ref),
        refs_field("requires", &input.dependencies),
        refs_field("provides", &input.provided_assertion_refs),
        text_field(label("restart-policy"), &input.restart_policy_ref),
        refs_field("policy", &input.policy_refs),
        refs_field("resource", &input.resource_refs),
        refs_field("effect-profile", &input.effect_profile_refs),
        passing_checks(&[
            "schema-known",
            "explicit-authority",
            "target-ref-bound",
            "policy-resource-effect-declared",
            "canonical-service-record",
        ]),
    ]))
}

pub fn unit_demand_value(input: &UnitDemandInput) -> Result<PackedValue> {
    validate_demand_input(input)?;
    let label = molten_preserves_core::view::FieldLabel;
    Ok(record("service-demand-v1", vec![
        string(SERVICE_DEMAND_SCHEMA),
        text_field(label("demand-id"), &input.demand_id),
        text_field(label("service-id"), &input.service_id),
        text_field(label("requester"), &input.requester_ref),
        optional_ref_field("manifest", input.manifest_ref.as_deref()),
        refs_field("policy", &input.policy_refs),
        passing_checks(&["canonical-demand", "explicit-requester", "startup-admission-required"]),
    ]))
}

pub fn unit_status_value(input: &UnitStatusInput) -> Result<PackedValue> {
    validate_status_input(input)?;
    let label = molten_preserves_core::view::FieldLabel;
    Ok(record("service-status-v1", vec![
        string(SERVICE_STATUS_SCHEMA),
        text_field(label("service-id"), &input.service_id),
        text_field(label("state"), &input.state),
        optional_ref_field("manifest", input.manifest_ref.as_deref()),
        refs_field("demands", &input.demand_refs),
        refs_field("dependencies", &input.dependency_status_refs),
        refs_field("readiness", &input.readiness_assertion_refs),
        refs_field("failures", &input.failure_refs),
        u64_field("restart-count", input.restart_count),
        refs_field("monitors", &input.monitor_refs),
        refs_field("replay", &input.replay_refs),
        passing_checks(&["canonical-status", "owned-assertion-refs", "replay-identity-bound"]),
    ]))
}

pub fn unit_supervisor_value(input: &UnitSupervisorInput) -> Result<PackedValue> {
    validate_supervisor_input(input)?;
    Ok(record("service-supervisor-v1", vec![
        string(SERVICE_SUPERVISOR_SCHEMA),
        text_field(molten_preserves_core::view::FieldLabel("supervisor-id"), &input.supervisor_id),
        refs_field("services", &input.service_ids),
        refs_field("links", &input.link_refs),
        refs_field("monitors", &input.monitor_refs),
        refs_field("policy", &input.policy_refs),
        passing_checks(&["logical-supervision", "no-os-parentage", "policy-declared"]),
    ]))
}

pub fn unit_link_value(input: &UnitLinkInput) -> Result<PackedValue> {
    validate_link_input(input)?;
    let label = molten_preserves_core::view::FieldLabel;
    Ok(record("service-link-v1", vec![
        string(SERVICE_LINK_SCHEMA),
        text_field(label("supervisor-id"), &input.supervisor_id),
        text_field(label("parent-service"), &input.parent_service_id),
        text_field(label("child-service"), &input.child_service_id),
        text_field(label("propagation"), &input.propagation),
        refs_field("policy", &input.policy_refs),
        passing_checks(&["logical-supervision", "no-os-parentage", "failure-propagation-declared"]),
    ]))
}

pub fn unit_monitor_value(input: &UnitMonitorInput) -> Result<PackedValue> {
    validate_monitor_input(input)?;
    let label = molten_preserves_core::view::FieldLabel;
    Ok(record("service-monitor-v1", vec![
        string(SERVICE_MONITOR_SCHEMA),
        text_field(label("monitor-id"), &input.monitor_id),
        text_field(label("service-id"), &input.service_id),
        text_field(label("observer"), &input.observer_ref),
        text_field(label("notification-policy"), &input.notification_policy),
        refs_field("policy", &input.policy_refs),
        passing_checks(&["logical-monitor", "observer-ref-bound", "no-os-parentage"]),
    ]))
}

pub fn unit_restart_policy_value(input: &UnitRestartPolicyInput) -> Result<PackedValue> {
    validate_restart_policy_input(input)?;
    Ok(record("service-restart-policy-v1", vec![
        string(SERVICE_RESTART_POLICY_SCHEMA),
        text_field(molten_preserves_core::view::FieldLabel("policy-id"), &input.policy_id),
        u64_field("max-attempts", input.max_attempts),
        u64_field("window-steps", input.window_steps),
        u64_field("backoff-steps", input.backoff_steps),
        refs_field("resource", &input.resource_refs),
        passing_checks(&["bounded-restart", "logical-time", "resource-declared"]),
    ]))
}

pub fn unit_restart_decision_value(input: &UnitRestartDecisionInput) -> Result<PackedValue> {
    validate_restart_decision_input(input)?;
    debug_assert!(!input.service_id.is_empty());
    debug_assert!(!input.policy_ref.is_empty());
    let label = molten_preserves_core::view::FieldLabel;
    Ok(record("service-restart-decision-v1", vec![
        string(SERVICE_RESTART_DECISION_SCHEMA),
        text_field(label("decision"), &input.decision),
        text_field(label("service-id"), &input.service_id),
        optional_ref_field("manifest", input.manifest_ref.as_deref()),
        text_field(label("policy"), &input.policy_ref),
        u64_field("attempt", input.attempt),
        u64_field("max-attempts", input.max_attempts),
        u64_field("window-step", input.window_step),
        u64_field("backoff-slot", input.backoff_slot),
        refs_field("prior-lifecycle", &input.prior_lifecycle_refs),
        refs_field("authority", &input.authority_refs),
        refs_field("resource", &input.resource_refs),
        refs_field("diagnostics", &input.diagnostics),
        passing_checks(&["bounded-restart", "logical-window", "replay-identity-bound"]),
    ]))
}

pub fn unit_lifecycle_receipt_value(input: &UnitLifecycleReceiptInput) -> Result<PackedValue> {
    validate_lifecycle_input(input)?;
    let label = molten_preserves_core::view::FieldLabel;
    Ok(record("service-lifecycle-receipt-v1", vec![
        string(SERVICE_LIFECYCLE_RECEIPT_SCHEMA),
        text_field(label("operation"), &input.operation),
        text_field(label("decision"), &input.decision),
        text_field(label("service-id"), &input.service_id),
        optional_ref_field("manifest", input.manifest_ref.as_deref()),
        optional_ref_field("status", input.status_ref.as_deref()),
        refs_field("authority", &input.authority_refs),
        refs_field("resource", &input.resource_refs),
        refs_field("effect-profile", &input.effect_profile_refs),
        refs_field("supervision", &input.supervision_refs),
        refs_field("diagnostics", &input.diagnostics),
        passing_checks(&["canonical-receipt", "decision-before-side-effects", "text-not-evidence"]),
    ]))
}

pub fn unit_cleanup_receipt_value(input: &UnitCleanupReceiptInput) -> Result<PackedValue> {
    validate_cleanup_input(input)?;
    debug_assert!(!input.service_id.is_empty());
    debug_assert!(!input.decision.is_empty());
    let label = molten_preserves_core::view::FieldLabel;
    Ok(record("service-cleanup-receipt-v1", vec![
        string(SERVICE_CLEANUP_RECEIPT_SCHEMA),
        text_field(label("decision"), &input.decision),
        text_field(label("service-id"), &input.service_id),
        optional_ref_field("manifest", input.manifest_ref.as_deref()),
        refs_field("authority", &input.authority_refs),
        refs_field("owned-assertions", &input.owned_assertion_refs),
        refs_field("observers", &input.observer_refs),
        refs_field("live-refs", &input.live_ref_refs),
        refs_field("exposed-refs", &input.exposed_ref_refs),
        refs_field("pending-effects", &input.pending_effect_refs),
        refs_field("retractions", &input.retraction_refs),
        refs_field("revocations", &input.revocation_refs),
        refs_field("retention", &input.retention_refs),
        refs_field("diagnostics", &input.diagnostics),
        passing_checks(&["canonical-cleanup", "owned-state-only", "retention-still-gates"]),
    ]))
}
