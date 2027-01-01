use super::*;
pub(super) struct Status;
impl crate::addressable_actor::ActorStatusPort for Status {
    fn publish_status(
        &mut self,
        status: &EntitySummary,
    ) -> crate::addressable_actor::PortResult<crate::addressable_actor::StatusObservation> {
        Ok(crate::addressable_actor::StatusObservation {
            status_ref: Some(
                crate::addressable_actor::identify_canonical_status(status)
                    .map_err(|error| super::super::port_error(error, false))?,
            ),
            outcome_unknown: false,
        })
    }
}

pub(super) fn problem(error: impl std::fmt::Debug) -> crate::failures::Failure {
    super::super::invalid(format!("native actor consumer: {error:?}"))
}

pub(super) fn operation_input(
    fence: &super::super::Fence,
    operation_id: &str,
    operation: &EntityOperation,
) -> crate::failures::Result<String> {
    let input_ref = crate::codec::canonical_hash(&crate::codec::record("native-actor-operation-v1", vec![
        crate::codec::string(operation_id),
        crate::codec::string(operation.kind()),
        crate::codec::string(&fence.actor_key_ref),
        crate::codec::string(&fence.placement_ref),
        crate::codec::u64_value(fence.generation),
        crate::codec::u64_value(fence.lifecycle_sequence),
    ]))?;
    let input_ref = identify_entity_operation(&input_ref, operation);
    Ok(input_ref)
}

pub(super) fn admission(
    configuration: &super::super::Configuration,
    host: &crate::addressable_actor::HostBindingFacts,
    fence: &super::super::Fence,
    observed: super::super::binding::Observation,
) -> EntityAdmissionFacts {
    EntityAdmissionFacts {
        profile_ref: host.profile_ref.clone(),
        system_extension_manifest_ref: host.system_extension_manifest_ref.clone(),
        authority_ref: observed.authority_ref,
        resource_ref: configuration.profile.resource_profile_ref.clone(),
        adapter_ref: observed.instance.profile_ref,
        policy_current: host.policy_current,
        capability_current: host.capability_current,
        placement_current: host.placement_current,
        generation_current: host.extension_generation == fence.generation,
        resources_admitted: host.resources_admitted,
        adapter_admitted: host.adapter_admitted,
    }
}
