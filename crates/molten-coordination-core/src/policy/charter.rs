//! The coordination service manifest: declared primitives, capacities, and the control-registry
//! group.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlServiceManifestInput {
    pub service_id: String,
    pub services: Vec<String>,
    pub control_group_ref: String,
    pub max_queue_items: u64,
    pub max_semaphore_holders: u64,
    pub max_rate_acquisitions: u64,
    pub barrier_parties: u64,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlServiceManifest {
    pub manifest_ref: String,
    pub service_id: String,
    pub services: Vec<String>,
    pub control_group_ref: String,
    pub max_queue_items: u64,
    pub max_semaphore_holders: u64,
    pub max_rate_acquisitions: u64,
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

fn validate_manifest_input(input: &ControlServiceManifestInput) -> crate::denial::Result<()> {
    crate::checks::validate_service_id(&input.service_id)?;
    crate::checks::validate_services(&input.services)?;
    crate::refcheck::validate_ref(
        &input.control_group_ref,
        crate::refcheck::FieldLabel("coordination control group ref"),
    )?;
    crate::refcheck::validate_refs(&input.policy_refs, "coordination manifest policy ref")?;
    crate::refcheck::validate_refs(&input.resource_refs, "coordination manifest resource ref")?;
    crate::checks::validate_capacity(input.max_queue_items, "coordination queue capacity")?;
    crate::checks::validate_capacity(input.max_semaphore_holders, "coordination semaphore capacity")?;
    crate::checks::validate_capacity(input.max_rate_acquisitions, "coordination rate limit")?;
    crate::checks::validate_capacity(input.barrier_parties, "coordination barrier parties")
}

pub fn control_service_manifest_value(
    input: &ControlServiceManifestInput,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    validate_manifest_input(input)?;
    debug_assert!(!input.service_id.is_empty());
    debug_assert!(!input.services.is_empty());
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
            input.max_queue_items,
        )]),
        molten_preserves_core::build::record("semaphore-capacity", vec![molten_preserves_core::build::u64_value(
            input.max_semaphore_holders,
        )]),
        molten_preserves_core::build::record("rate-limit", vec![molten_preserves_core::build::u64_value(
            input.max_rate_acquisitions,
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

pub fn parse_control_service_manifest(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::denial::Result<ControlServiceManifest> {
    let fields = crate::values::simple_record(value, "coordination-service-manifest-v1", 11)?;
    crate::values::require_schema(
        &fields[0],
        molten_preserves_core::schema::COORDINATION_SERVICE_MANIFEST_SCHEMA,
        crate::refcheck::FieldLabel("coordination manifest schema"),
    )?;
    let input = ControlServiceManifestInput {
        service_id: crate::values::record_string(&fields[1], "service-id")?,
        services: crate::values::record_string_sequence(&fields[2], "services")?,
        control_group_ref: crate::values::record_ref(&fields[3], "control-group")?,
        max_queue_items: crate::values::record_u64(&fields[4], "queue-capacity")?,
        max_semaphore_holders: crate::values::record_u64(&fields[5], "semaphore-capacity")?,
        max_rate_acquisitions: crate::values::record_u64(&fields[6], "rate-limit")?,
        barrier_parties: crate::values::record_u64(&fields[7], "barrier-parties")?,
        policy_refs: crate::values::record_ref_sequence(&fields[8], "policy")?,
        resource_refs: crate::values::record_ref_sequence(&fields[9], "resource")?,
    };
    crate::checks::validate_service_id(&input.service_id)?;
    crate::checks::validate_services(&input.services)?;
    crate::values::require_check(
        &crate::values::parse_checks(&fields[10])?,
        "control-plane-service",
        crate::refcheck::FieldLabel("coordination manifest"),
    )?;
    debug_assert!(!input.service_id.is_empty());
    debug_assert!(!input.services.is_empty());
    Ok(ControlServiceManifest {
        manifest_ref: crate::values::canonical_hash(value),
        service_id: input.service_id,
        services: input.services,
        control_group_ref: input.control_group_ref,
        max_queue_items: input.max_queue_items,
        max_semaphore_holders: input.max_semaphore_holders,
        max_rate_acquisitions: input.max_rate_acquisitions,
        barrier_parties: input.barrier_parties,
        policy_refs: input.policy_refs,
        resource_refs: input.resource_refs,
        value: value.clone(),
    })
}
