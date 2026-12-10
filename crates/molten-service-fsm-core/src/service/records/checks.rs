//! Per-record validation of builder inputs and of parsed records.

use super::inputs::*;
use super::kinds::*;
use super::rules::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn validate_manifest_input(input: &ServiceManifestInput) -> Result<()> {
    validate_service_id(&input.service_id, "service manifest service id")?;
    require_ref(&input.owner_authority_ref, "service manifest owner authority ref")?;
    require_ref(&input.target_ref, "service manifest target ref")?;
    validate_service_ids(&input.dependencies, "service dependency")?;
    validate_refs(&input.provided_assertion_refs, "provided assertion ref")?;
    require_ref(&input.restart_policy_ref, "service restart policy ref")?;
    validate_refs(&input.policy_refs, "service policy ref")?;
    validate_refs(&input.resource_refs, "service resource ref")?;
    validate_refs(&input.effect_profile_refs, "service effect profile ref")?;
    require_non_empty_refs(&input.policy_refs, "service policy refs")?;
    require_non_empty_refs(&input.resource_refs, "service resource refs")?;
    require_non_empty_refs(&input.effect_profile_refs, "service effect profile refs")
}

pub(super) fn validate_manifest_parsed(manifest: &ServiceManifest) -> Result<()> {
    validate_service_id(&manifest.service_id, "service manifest service id")?;
    require_ref(&manifest.owner_authority_ref, "service manifest owner authority ref")?;
    require_ref(&manifest.target_ref, "service manifest target ref")?;
    validate_service_ids(&manifest.dependencies, "service dependency")?;
    require_ref(&manifest.restart_policy_ref, "service restart policy ref")?;
    require_non_empty_refs(&manifest.policy_refs, "service policy refs")?;
    require_non_empty_refs(&manifest.resource_refs, "service resource refs")?;
    require_non_empty_refs(&manifest.effect_profile_refs, "service effect profile refs")
}

pub(super) fn validate_demand_input(input: &ServiceDemandInput) -> Result<()> {
    validate_non_empty(&input.demand_id, "service demand id")?;
    validate_service_id(&input.service_id, "service demand service id")?;
    require_ref(&input.requester_ref, "service demand requester ref")?;
    validate_optional_ref(input.manifest_ref.as_deref(), "service demand manifest ref")?;
    validate_refs(&input.policy_refs, "service demand policy ref")
}

pub(super) fn validate_status_input(input: &ServiceStatusInput) -> Result<()> {
    validate_service_id(&input.service_id, "service status service id")?;
    validate_state(&input.state)?;
    validate_optional_ref(input.manifest_ref.as_deref(), "service status manifest ref")?;
    validate_refs(&input.demand_refs, "service status demand ref")?;
    validate_refs(&input.dependency_status_refs, "service dependency status ref")?;
    validate_refs(&input.readiness_assertion_refs, "service readiness assertion ref")?;
    validate_refs(&input.failure_refs, "service failure ref")?;
    validate_refs(&input.monitor_refs, "service monitor ref")?;
    validate_refs(&input.replay_refs, "service replay ref")
}

pub(super) fn validate_supervisor_input(input: &ServiceSupervisorInput) -> Result<()> {
    validate_non_empty(&input.supervisor_id, "service supervisor id")?;
    validate_service_ids(&input.service_ids, "supervised service")?;
    validate_refs(&input.link_refs, "service link ref")?;
    validate_refs(&input.monitor_refs, "service monitor ref")?;
    validate_refs(&input.policy_refs, "service supervisor policy ref")
}

pub(super) fn validate_link_input(input: &ServiceLinkInput) -> Result<()> {
    validate_link_fields(&input.supervisor_id, &input.parent_service_id, &input.child_service_id)?;
    validate_propagation(&input.propagation)?;
    validate_refs(&input.policy_refs, "service link policy ref")
}

pub(super) fn validate_link_parsed(link: &ServiceLink) -> Result<()> {
    validate_link_fields(&link.supervisor_id, &link.parent_service_id, &link.child_service_id)?;
    validate_propagation(&link.propagation)?;
    validate_refs(&link.policy_refs, "service link policy ref")
}

fn validate_link_fields(supervisor_id: &str, parent_service_id: &str, child_service_id: &str) -> Result<()> {
    validate_non_empty(supervisor_id, "service link supervisor id")?;
    validate_service_id(parent_service_id, "service link parent service id")?;
    validate_service_id(child_service_id, "service link child service id")
}

pub(super) fn validate_monitor_input(input: &ServiceMonitorInput) -> Result<()> {
    validate_monitor_fields(&input.monitor_id, &input.service_id, &input.observer_ref)?;
    validate_notification_policy(&input.notification_policy)?;
    validate_refs(&input.policy_refs, "service monitor policy ref")
}

pub(super) fn validate_monitor_parsed(monitor: &ServiceMonitor) -> Result<()> {
    validate_monitor_fields(&monitor.monitor_id, &monitor.service_id, &monitor.observer_ref)?;
    validate_notification_policy(&monitor.notification_policy)?;
    validate_refs(&monitor.policy_refs, "service monitor policy ref")
}

fn validate_monitor_fields(monitor_id: &str, service_id: &str, observer_ref: &str) -> Result<()> {
    validate_non_empty(monitor_id, "service monitor id")?;
    validate_service_id(service_id, "service monitor service id")?;
    require_ref(observer_ref, "service monitor observer ref")
}

pub(super) fn validate_restart_policy_input(input: &ServiceRestartPolicyInput) -> Result<()> {
    validate_restart_window(&input.policy_id, input.window_steps)?;
    validate_refs(&input.resource_refs, "service restart resource ref")?;
    require_non_empty_refs(&input.resource_refs, "service restart resource refs")
}

pub(super) fn validate_restart_policy_parsed(policy: &ServiceRestartPolicy) -> Result<()> {
    validate_restart_window(&policy.policy_id, policy.window_steps)?;
    require_non_empty_refs(&policy.resource_refs, "service restart resource refs")
}

fn validate_restart_window(policy_id: &str, window_steps: u64) -> Result<()> {
    validate_non_empty(policy_id, "service restart policy id")?;
    if window_steps == 0 {
        return Err(denied("service restart policy window must be positive"));
    }
    Ok(())
}

pub(super) fn validate_restart_decision_input(input: &ServiceRestartDecisionInput) -> Result<()> {
    validate_decision(&input.decision)?;
    validate_service_id(&input.service_id, "service restart decision service id")?;
    validate_optional_ref(input.manifest_ref.as_deref(), "service restart decision manifest ref")?;
    require_ref(&input.policy_ref, "service restart decision policy ref")?;
    validate_refs(&input.prior_lifecycle_refs, "service restart decision lifecycle ref")?;
    validate_refs(&input.authority_refs, "service restart decision authority ref")?;
    validate_refs(&input.resource_refs, "service restart decision resource ref")?;
    validate_diagnostics(&input.diagnostics)
}

pub(super) fn validate_restart_decision_parsed(decision: &ServiceRestartDecision) -> Result<()> {
    validate_decision(&decision.decision)?;
    validate_service_id(&decision.service_id, "service restart decision service id")?;
    require_ref(&decision.policy_ref, "service restart decision policy ref")?;
    validate_diagnostics(&decision.diagnostics)
}

pub(super) fn validate_lifecycle_input(input: &ServiceLifecycleReceiptInput) -> Result<()> {
    validate_operation(&input.operation)?;
    validate_decision(&input.decision)?;
    validate_service_id(&input.service_id, "service lifecycle service id")?;
    validate_optional_ref(input.manifest_ref.as_deref(), "service lifecycle manifest ref")?;
    validate_optional_ref(input.status_ref.as_deref(), "service lifecycle status ref")?;
    validate_refs(&input.authority_refs, "service lifecycle authority ref")?;
    validate_refs(&input.resource_refs, "service lifecycle resource ref")?;
    validate_refs(&input.effect_profile_refs, "service lifecycle effect profile ref")?;
    validate_refs(&input.supervision_refs, "service lifecycle supervision ref")?;
    validate_diagnostics(&input.diagnostics)
}

pub(super) fn validate_lifecycle_parsed(receipt: &ServiceLifecycleReceipt) -> Result<()> {
    validate_operation(&receipt.operation)?;
    validate_decision(&receipt.decision)?;
    validate_service_id(&receipt.service_id, "service lifecycle service id")?;
    validate_refs(&receipt.supervision_refs, "service lifecycle supervision ref")?;
    validate_diagnostics(&receipt.diagnostics)
}

pub(super) fn validate_cleanup_input(input: &ServiceCleanupReceiptInput) -> Result<()> {
    validate_decision(&input.decision)?;
    validate_service_id(&input.service_id, "service cleanup service id")?;
    validate_optional_ref(input.manifest_ref.as_deref(), "service cleanup manifest ref")?;
    validate_refs(&input.authority_refs, "service cleanup authority ref")?;
    validate_refs(&input.owned_assertion_refs, "service cleanup owned assertion ref")?;
    validate_refs(&input.observer_refs, "service cleanup observer ref")?;
    validate_refs(&input.live_ref_refs, "service cleanup live ref")?;
    validate_refs(&input.exposed_ref_refs, "service cleanup exposed ref")?;
    validate_refs(&input.pending_effect_refs, "service cleanup pending effect ref")?;
    validate_cleanup_outcome(&input.retraction_refs, &input.revocation_refs, &input.retention_refs)?;
    validate_diagnostics(&input.diagnostics)
}

pub(super) fn validate_cleanup_parsed(receipt: &ServiceCleanupReceipt) -> Result<()> {
    validate_decision(&receipt.decision)?;
    validate_service_id(&receipt.service_id, "service cleanup service id")?;
    validate_cleanup_outcome(&receipt.retraction_refs, &receipt.revocation_refs, &receipt.retention_refs)?;
    validate_diagnostics(&receipt.diagnostics)
}

fn validate_cleanup_outcome(retractions: &[String], revocations: &[String], retention: &[String]) -> Result<()> {
    validate_refs(retractions, "service cleanup retraction ref")?;
    validate_refs(revocations, "service cleanup revocation ref")?;
    validate_refs(retention, "service cleanup retention ref")
}
