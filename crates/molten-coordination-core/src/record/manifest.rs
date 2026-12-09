//! The coordination service manifest: declared primitives, capacities, and the control-registry
//! group.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoordinationServiceManifestInput {
    pub service_id: String,
    pub services: Vec<String>,
    pub control_group_ref: String,
    pub queue_capacity: u64,
    pub semaphore_capacity: u64,
    pub rate_limit: u64,
    pub barrier_parties: u64,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoordinationServiceManifest {
    pub manifest_ref: String,
    pub service_id: String,
    pub services: Vec<String>,
    pub control_group_ref: String,
    pub queue_capacity: u64,
    pub semaphore_capacity: u64,
    pub rate_limit: u64,
    pub barrier_parties: u64,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

/// Every primitive the coordination service implements, in manifest order.
pub fn supported_services() -> Vec<String> {
    [
        crate::vocab::SERVICE_LOCK,
        crate::vocab::SERVICE_QUEUE,
        crate::vocab::SERVICE_SEMAPHORE,
        crate::vocab::SERVICE_RATE_LIMIT,
        crate::vocab::SERVICE_ELECTION,
        crate::vocab::SERVICE_BARRIER,
        crate::vocab::SERVICE_REGISTRY,
    ]
    .iter()
    .map(|service| (*service).to_owned())
    .collect()
}

fn validate_manifest_input(input: &CoordinationServiceManifestInput) -> crate::error::Result<()> {
    crate::validate::validate_service_id(&input.service_id)?;
    crate::validate::validate_services(&input.services)?;
    crate::refs::validate_ref(&input.control_group_ref, "coordination control group ref")?;
    crate::refs::validate_refs(&input.policy_refs, "coordination manifest policy ref")?;
    crate::refs::validate_refs(&input.resource_refs, "coordination manifest resource ref")?;
    crate::validate::validate_capacity(input.queue_capacity, "coordination queue capacity")?;
    crate::validate::validate_capacity(input.semaphore_capacity, "coordination semaphore capacity")?;
    crate::validate::validate_capacity(input.rate_limit, "coordination rate limit")?;
    crate::validate::validate_capacity(input.barrier_parties, "coordination barrier parties")
}

pub fn coordination_service_manifest_value(
    input: &CoordinationServiceManifestInput,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    validate_manifest_input(input)?;
    Ok(molten_preserves_core::build::record("coordination-service-manifest-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::COORDINATION_SERVICE_MANIFEST_SCHEMA),
        molten_preserves_core::build::record("service-id", vec![molten_preserves_core::build::string(
            &input.service_id,
        )]),
        molten_preserves_core::build::record("services", vec![crate::values::strings_sequence(&input.services)]),
        molten_preserves_core::build::record("control-group", vec![molten_preserves_core::build::string(
            &input.control_group_ref,
        )]),
        molten_preserves_core::build::record("queue-capacity", vec![molten_preserves_core::build::u64_value(
            input.queue_capacity,
        )]),
        molten_preserves_core::build::record("semaphore-capacity", vec![molten_preserves_core::build::u64_value(
            input.semaphore_capacity,
        )]),
        molten_preserves_core::build::record("rate-limit", vec![molten_preserves_core::build::u64_value(
            input.rate_limit,
        )]),
        molten_preserves_core::build::record("barrier-parties", vec![molten_preserves_core::build::u64_value(
            input.barrier_parties,
        )]),
        molten_preserves_core::build::record("policy", vec![crate::values::strings_sequence(&input.policy_refs)]),
        molten_preserves_core::build::record("resource", vec![crate::values::strings_sequence(&input.resource_refs)]),
        crate::values::checks_value(&[
            ("control-plane-service", "pass"),
            ("explicit-primitives", "pass"),
            ("no-actor-traffic", "pass"),
        ]),
    ]))
}

pub fn parse_coordination_service_manifest(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<CoordinationServiceManifest> {
    let fields = crate::values::simple_record(value, "coordination-service-manifest-v1", 11)?;
    crate::values::require_schema(
        &fields[0],
        molten_preserves_core::schema::COORDINATION_SERVICE_MANIFEST_SCHEMA,
        "coordination manifest schema",
    )?;
    let input = CoordinationServiceManifestInput {
        service_id: crate::values::record_string(&fields[1], "service-id")?,
        services: crate::values::record_string_sequence(&fields[2], "services")?,
        control_group_ref: crate::values::record_ref(&fields[3], "control-group")?,
        queue_capacity: crate::values::record_u64(&fields[4], "queue-capacity")?,
        semaphore_capacity: crate::values::record_u64(&fields[5], "semaphore-capacity")?,
        rate_limit: crate::values::record_u64(&fields[6], "rate-limit")?,
        barrier_parties: crate::values::record_u64(&fields[7], "barrier-parties")?,
        policy_refs: crate::values::record_ref_sequence(&fields[8], "policy")?,
        resource_refs: crate::values::record_ref_sequence(&fields[9], "resource")?,
    };
    crate::validate::validate_service_id(&input.service_id)?;
    crate::validate::validate_services(&input.services)?;
    crate::values::require_check(
        &crate::values::parse_checks(&fields[10])?,
        "control-plane-service",
        "coordination manifest",
    )?;
    Ok(CoordinationServiceManifest {
        manifest_ref: crate::values::canonical_hash(value),
        service_id: input.service_id,
        services: input.services,
        control_group_ref: input.control_group_ref,
        queue_capacity: input.queue_capacity,
        semaphore_capacity: input.semaphore_capacity,
        rate_limit: input.rate_limit,
        barrier_parties: input.barrier_parties,
        policy_refs: input.policy_refs,
        resource_refs: input.resource_refs,
        value: value.clone(),
    })
}
