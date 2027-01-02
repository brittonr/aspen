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
pub fn parse_unit_manifest(value: &PackedValue) -> Result<UnitManifest> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = labelled_fields(value, "service-manifest-v1", 11)?;
    require_schema(&fields[0], SERVICE_MANIFEST_SCHEMA, field("service manifest schema"))?;
    let checks = parse_checks(&fields[10])?;
    require_check(&checks, "explicit-authority", field("service manifest"))?;
    require_check(&checks, "policy-resource-effect-declared", field("service manifest"))?;
    let manifest = UnitManifest {
        manifest_ref: canonical_hash(value),
        service_id: record_string(&fields[1], "service-id")?,
        owner_authority_ref: record_ref(&fields[2], "owner")?,
        target_ref: record_ref(&fields[3], "target")?,
        dependencies: parse_unit_id_sequence(&fields[4], "requires")?,
        provided_assertion_refs: parse_ref_sequence(&fields[5], "provides")?,
        restart_policy_ref: record_ref(&fields[6], "restart-policy")?,
        policy_refs: parse_ref_sequence(&fields[7], "policy")?,
        resource_refs: parse_ref_sequence(&fields[8], "resource")?,
        effect_profile_refs: parse_ref_sequence(&fields[9], "effect-profile")?,
        value: value.clone(),
    };
    validate_manifest_parsed(&manifest)?;
    debug_assert!(!manifest.manifest_ref.is_empty());
    debug_assert!(!manifest.service_id.is_empty());
    Ok(manifest)
}

pub fn parse_unit_demand(value: &PackedValue) -> Result<UnitDemand> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = labelled_fields(value, "service-demand-v1", 7)?;
    require_schema(&fields[0], SERVICE_DEMAND_SCHEMA, field("service demand schema"))?;
    let checks = parse_checks(&fields[6])?;
    require_check(&checks, "startup-admission-required", field("service demand"))?;
    let demand = UnitDemand {
        demand_ref: canonical_hash(value),
        demand_id: record_string(&fields[1], "demand-id")?,
        service_id: record_string(&fields[2], "service-id")?,
        requester_ref: record_ref(&fields[3], "requester")?,
        manifest_ref: record_optional_ref(&fields[4], "manifest")?,
        policy_refs: parse_ref_sequence(&fields[5], "policy")?,
        value: value.clone(),
    };
    validate_unit_id(&demand.service_id, field("service demand service id"))?;
    validate_non_empty(&demand.demand_id, field("service demand id"))?;
    Ok(demand)
}

pub fn parse_unit_status(value: &PackedValue) -> Result<UnitStatus> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = labelled_fields(value, "service-status-v1", 12)?;
    require_schema(&fields[0], SERVICE_STATUS_SCHEMA, field("service status schema"))?;
    let checks = parse_checks(&fields[11])?;
    require_check(&checks, "replay-identity-bound", field("service status"))?;
    let status = UnitStatus {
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
    validate_unit_id(&status.service_id, field("service status service id"))?;
    validate_state(&status.state)?;
    debug_assert!(!status.status_ref.is_empty());
    debug_assert!(!status.state.is_empty());
    Ok(status)
}

pub fn parse_unit_supervisor(value: &PackedValue) -> Result<UnitSupervisor> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = labelled_fields(value, "service-supervisor-v1", 7)?;
    require_schema(&fields[0], SERVICE_SUPERVISOR_SCHEMA, field("service supervisor schema"))?;
    let checks = parse_checks(&fields[6])?;
    require_check(&checks, "logical-supervision", field("service supervisor"))?;
    let supervisor = UnitSupervisor {
        supervisor_ref: canonical_hash(value),
        supervisor_id: record_string(&fields[1], "supervisor-id")?,
        service_ids: parse_unit_id_sequence(&fields[2], "services")?,
        link_refs: parse_ref_sequence(&fields[3], "links")?,
        monitor_refs: parse_ref_sequence(&fields[4], "monitors")?,
        policy_refs: parse_ref_sequence(&fields[5], "policy")?,
        value: value.clone(),
    };
    validate_non_empty(&supervisor.supervisor_id, field("service supervisor id"))?;
    Ok(supervisor)
}

pub fn parse_unit_link(value: &PackedValue) -> Result<UnitLink> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = labelled_fields(value, "service-link-v1", 7)?;
    require_schema(&fields[0], SERVICE_LINK_SCHEMA, field("service link schema"))?;
    let checks = parse_checks(&fields[6])?;
    require_check(&checks, "no-os-parentage", field("service link"))?;
    let link = UnitLink {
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

pub fn parse_unit_monitor(value: &PackedValue) -> Result<UnitMonitor> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = labelled_fields(value, "service-monitor-v1", 7)?;
    require_schema(&fields[0], SERVICE_MONITOR_SCHEMA, field("service monitor schema"))?;
    let checks = parse_checks(&fields[6])?;
    require_check(&checks, "observer-ref-bound", field("service monitor"))?;
    let monitor = UnitMonitor {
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
