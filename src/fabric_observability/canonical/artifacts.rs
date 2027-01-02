use super::*;

// r[impl molten.fabric_observability.integrity_readonly]
pub fn integrity_plan(
    profile: &ObservationProfile,
    plan: &IntegrityPlan,
) -> crate::failures::Result<Artifact<IntegrityPlan>> {
    let probe = evaluate_integrity_plan(profile, plan, &[], &ScanCompletion {
        scanned_items: 0,
        declared_items: plan.targets.len(),
        exhausted: false,
        cancelled: false,
        unavailable: false,
    });
    let structural_issues = probe
        .issues
        .iter()
        .filter(|issue| !matches!(issue, ObservabilityIssue::PartialScan))
        .cloned()
        .collect::<Vec<_>>();
    require_valid("integrity plan", &structural_issues)?;
    artifact(plan.clone(), integrity_plan_value(plan))
}

pub fn scan_observation(
    plan: &IntegrityPlan,
    observation: &ScanObservation,
) -> crate::failures::Result<Artifact<ScanObservation>> {
    let issues = validate_scan_observation(plan, observation);
    require_valid("scan observation", &issues)?;
    artifact(observation.clone(), scan_observation_value(observation))
}

pub fn integrity_result(
    profile: &ObservationProfile,
    result: &IntegrityResult,
) -> crate::failures::Result<Artifact<IntegrityResult>> {
    let issues = validate_integrity_result(profile, result);
    require_valid("integrity result", &issues)?;
    artifact(result.clone(), integrity_result_value(result))
}

// r[impl molten.fabric_observability.adapter_contract]
pub fn observation_adapter_profile(
    observation_profile: &ObservationProfile,
    adapter: &ObservationAdapterProfile,
) -> crate::failures::Result<Artifact<ObservationAdapterProfile>> {
    let issues = validate_adapter_profile(observation_profile, adapter);
    require_valid("observation adapter profile", &issues)?;
    artifact(adapter.clone(), adapter_profile_value(adapter))
}

pub fn adapter_outcome(
    profile: &ObservationProfile,
    adapter: &ObservationAdapterProfile,
    outcome: &AdapterOutcome,
) -> crate::failures::Result<Artifact<AdapterOutcome>> {
    let issues = validate_adapter_outcome(profile, adapter, outcome);
    require_valid("adapter outcome", &issues)?;
    artifact(outcome.clone(), adapter_outcome_value(outcome))
}

pub fn adapter_status(
    profile: &ObservationProfile,
    adapter: &ObservationAdapterProfile,
    status: &ObservationAdapterStatus,
) -> crate::failures::Result<Artifact<ObservationAdapterStatus>> {
    let issues = validate_adapter_status(profile, adapter, status);
    require_valid("adapter status", &issues)?;
    artifact(status.clone(), adapter_status_value(status))
}

// r[impl molten.fabric_observability.health_scope]
pub fn observation_snapshot(
    profile: &ObservationProfile,
    snapshot: &ObservationSnapshot,
    as_of_tick: u64,
) -> crate::failures::Result<Artifact<ObservationSnapshot>> {
    let issues = validate_snapshot(profile, snapshot, as_of_tick);
    require_valid("observation snapshot", &issues)?;
    artifact(snapshot.clone(), observation_snapshot_value(snapshot))
}

pub fn port_descriptors(profile_ref: &str) -> Vec<crate::fabric::FabricPortDescriptor> {
    vec![
        observation_port_descriptor(profile_ref),
        integrity_port_descriptor(profile_ref),
    ]
}

fn observation_port_descriptor(profile_ref: &str) -> crate::fabric::FabricPortDescriptor {
    crate::fabric::FabricPortDescriptor {
        schema: crate::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: FABRIC_OBSERVATION_PORT_ID.to_string(),
        version: FABRIC_OBSERVABILITY_PORT_VERSION.to_string(),
        class: crate::fabric::FabricPortClass::Evidence,
        operation_classes: vec![
            "emit-event".to_string(),
            "emit-sample".to_string(),
            "evaluate-health".to_string(),
            "export".to_string(),
            "snapshot".to_string(),
            "status".to_string(),
        ],
        input_schema_refs: vec![METRIC_SAMPLE_SCHEMA.to_string(), OBSERVATION_PROFILE_SCHEMA.to_string()],
        output_schema_refs: vec![
            OBSERVATION_ADAPTER_STATUS_SCHEMA.to_string(),
            OBSERVATION_SNAPSHOT_SCHEMA.to_string(),
        ],
        authority_requirements: vec![
            crate::fabric::FabricAuthority::Time,
            crate::fabric::FabricAuthority::Resources,
            crate::fabric::FabricAuthority::Evidence,
        ],
        resource_requirements: vec![
            crate::fabric::FabricResource::Memory,
            crate::fabric::FabricResource::NetworkBytes,
            crate::fabric::FabricResource::QueueDepth,
            crate::fabric::FabricResource::LogicalTime,
            crate::fabric::FabricResource::Diagnostics,
        ],
        determinism: crate::fabric::DeterminismClass::ExternalEffect,
        replay: crate::fabric::ReplayClass::RecordedEffectRequired,
        implementation_profile: "bounded-canonical-observation-adapter".to_string(),
        conformance_refs: vec![profile_ref.to_string()],
        non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: true,
    }
}

fn integrity_port_descriptor(profile_ref: &str) -> crate::fabric::FabricPortDescriptor {
    crate::fabric::FabricPortDescriptor {
        schema: crate::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: FABRIC_INTEGRITY_PORT_ID.to_string(),
        version: FABRIC_OBSERVABILITY_PORT_VERSION.to_string(),
        class: crate::fabric::FabricPortClass::Evidence,
        operation_classes: vec![
            "plan".to_string(),
            "scan".to_string(),
            "status".to_string(),
            "verify".to_string(),
        ],
        input_schema_refs: vec![INTEGRITY_PLAN_SCHEMA.to_string()],
        output_schema_refs: vec![
            INTEGRITY_FINDING_SCHEMA.to_string(),
            SCAN_OBSERVATION_SCHEMA.to_string(),
        ],
        authority_requirements: vec![
            crate::fabric::FabricAuthority::DurableState,
            crate::fabric::FabricAuthority::Resources,
            crate::fabric::FabricAuthority::Evidence,
        ],
        resource_requirements: vec![
            crate::fabric::FabricResource::Memory,
            crate::fabric::FabricResource::StorageBytes,
            crate::fabric::FabricResource::Diagnostics,
        ],
        determinism: crate::fabric::DeterminismClass::ExternalEffect,
        replay: crate::fabric::ReplayClass::RecordedEffectRequired,
        implementation_profile: "read-only-capability-rooted-scan".to_string(),
        conformance_refs: vec![profile_ref.to_string()],
        non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: true,
    }
}
