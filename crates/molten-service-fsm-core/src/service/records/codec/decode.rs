//! Readers of the declaration records: manifests, demands, statuses, supervisors, links and
//! monitors.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::super::checks::*;
use super::super::kinds::*;
use super::super::rules::*;
use super::shape::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn parse_service_manifest(value: &PackedValue) -> Result<ServiceManifest> {
    let fields = labelled_fields(value, "service-manifest-v1", 11)?;
    require_schema(&fields[0], SERVICE_MANIFEST_SCHEMA, "service manifest schema")?;
    let checks = parse_checks(&fields[10])?;
    require_check(&checks, "explicit-authority", "service manifest")?;
    require_check(&checks, "policy-resource-effect-declared", "service manifest")?;
    let manifest = ServiceManifest {
        manifest_ref: canonical_hash(value),
        service_id: record_string(&fields[1], "service-id")?,
        owner_authority_ref: record_ref(&fields[2], "owner")?,
        target_ref: record_ref(&fields[3], "target")?,
        dependencies: parse_service_id_sequence(&fields[4], "requires")?,
        provided_assertion_refs: parse_ref_sequence(&fields[5], "provides")?,
        restart_policy_ref: record_ref(&fields[6], "restart-policy")?,
        policy_refs: parse_ref_sequence(&fields[7], "policy")?,
        resource_refs: parse_ref_sequence(&fields[8], "resource")?,
        effect_profile_refs: parse_ref_sequence(&fields[9], "effect-profile")?,
        value: value.clone(),
    };
    validate_manifest_parsed(&manifest)?;
    Ok(manifest)
}

pub fn parse_service_demand(value: &PackedValue) -> Result<ServiceDemand> {
    let fields = labelled_fields(value, "service-demand-v1", 7)?;
    require_schema(&fields[0], SERVICE_DEMAND_SCHEMA, "service demand schema")?;
    let checks = parse_checks(&fields[6])?;
    require_check(&checks, "startup-admission-required", "service demand")?;
    let demand = ServiceDemand {
        demand_ref: canonical_hash(value),
        demand_id: record_string(&fields[1], "demand-id")?,
        service_id: record_string(&fields[2], "service-id")?,
        requester_ref: record_ref(&fields[3], "requester")?,
        manifest_ref: record_optional_ref(&fields[4], "manifest")?,
        policy_refs: parse_ref_sequence(&fields[5], "policy")?,
        value: value.clone(),
    };
    validate_service_id(&demand.service_id, "service demand service id")?;
    validate_non_empty(&demand.demand_id, "service demand id")?;
    Ok(demand)
}

pub fn parse_service_status(value: &PackedValue) -> Result<ServiceStatus> {
    let fields = labelled_fields(value, "service-status-v1", 12)?;
    require_schema(&fields[0], SERVICE_STATUS_SCHEMA, "service status schema")?;
    let checks = parse_checks(&fields[11])?;
    require_check(&checks, "replay-identity-bound", "service status")?;
    let status = ServiceStatus {
        status_ref: canonical_hash(value),
        service_id: record_string(&fields[1], "service-id")?,
        state: record_string(&fields[2], "state")?,
        manifest_ref: record_optional_ref(&fields[3], "manifest")?,
        demand_refs: parse_ref_sequence(&fields[4], "demands")?,
        dependency_status_refs: parse_ref_sequence(&fields[5], "dependencies")?,
        readiness_assertion_refs: parse_ref_sequence(&fields[6], "readiness")?,
        failure_refs: parse_ref_sequence(&fields[7], "failures")?,
        restart_count: record_u64(&fields[8], "restart-count")?,
        monitor_refs: parse_ref_sequence(&fields[9], "monitors")?,
        replay_refs: parse_ref_sequence(&fields[10], "replay")?,
        value: value.clone(),
    };
    validate_service_id(&status.service_id, "service status service id")?;
    validate_state(&status.state)?;
    Ok(status)
}

pub fn parse_service_supervisor(value: &PackedValue) -> Result<ServiceSupervisor> {
    let fields = labelled_fields(value, "service-supervisor-v1", 7)?;
    require_schema(&fields[0], SERVICE_SUPERVISOR_SCHEMA, "service supervisor schema")?;
    let checks = parse_checks(&fields[6])?;
    require_check(&checks, "logical-supervision", "service supervisor")?;
    let supervisor = ServiceSupervisor {
        supervisor_ref: canonical_hash(value),
        supervisor_id: record_string(&fields[1], "supervisor-id")?,
        service_ids: parse_service_id_sequence(&fields[2], "services")?,
        link_refs: parse_ref_sequence(&fields[3], "links")?,
        monitor_refs: parse_ref_sequence(&fields[4], "monitors")?,
        policy_refs: parse_ref_sequence(&fields[5], "policy")?,
        value: value.clone(),
    };
    validate_non_empty(&supervisor.supervisor_id, "service supervisor id")?;
    Ok(supervisor)
}

pub fn parse_service_link(value: &PackedValue) -> Result<ServiceLink> {
    let fields = labelled_fields(value, "service-link-v1", 7)?;
    require_schema(&fields[0], SERVICE_LINK_SCHEMA, "service link schema")?;
    let checks = parse_checks(&fields[6])?;
    require_check(&checks, "no-os-parentage", "service link")?;
    let link = ServiceLink {
        link_ref: canonical_hash(value),
        supervisor_id: record_string(&fields[1], "supervisor-id")?,
        parent_service_id: record_string(&fields[2], "parent-service")?,
        child_service_id: record_string(&fields[3], "child-service")?,
        propagation: record_string(&fields[4], "propagation")?,
        policy_refs: parse_ref_sequence(&fields[5], "policy")?,
        value: value.clone(),
    };
    validate_link_parsed(&link)?;
    Ok(link)
}

pub fn parse_service_monitor(value: &PackedValue) -> Result<ServiceMonitor> {
    let fields = labelled_fields(value, "service-monitor-v1", 7)?;
    require_schema(&fields[0], SERVICE_MONITOR_SCHEMA, "service monitor schema")?;
    let checks = parse_checks(&fields[6])?;
    require_check(&checks, "observer-ref-bound", "service monitor")?;
    let monitor = ServiceMonitor {
        monitor_ref: canonical_hash(value),
        monitor_id: record_string(&fields[1], "monitor-id")?,
        service_id: record_string(&fields[2], "service-id")?,
        observer_ref: record_ref(&fields[3], "observer")?,
        notification_policy: record_string(&fields[4], "notification-policy")?,
        policy_refs: parse_ref_sequence(&fields[5], "policy")?,
        value: value.clone(),
    };
    validate_monitor_parsed(&monitor)?;
    Ok(monitor)
}
