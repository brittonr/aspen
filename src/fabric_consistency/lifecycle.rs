// r[impl molten.fabric_consistency.extension_port]
// r[impl molten.fabric_consistency.group_isolation]
pub fn apply_outcome(
    binding: &super::Group,
    plan: &super::PortPlan,
    outcome: &super::Port,
) -> crate::failures::Result<super::Group> {
    validate_application_binding(binding, plan, outcome)?;
    if outcome.kind.is_non_mutating_failure() {
        return Ok(binding.clone());
    }
    let mut input = binding_input(binding);
    match (&plan.operation, outcome.kind) {
        (super::Request::Open { .. }, super::Kind::Opened) => {}
        (super::Request::Drain, super::Kind::Drained) => {}
        (super::Request::Remove, super::Kind::Removed) => {}
        (
            super::Request::Configure {
                transition:
                    super::ConfigurationTransition::StaticMembershipRefresh {
                        next_membership_ref,
                        next_config_epoch,
                    },
            },
            super::Kind::ConfigurationApplied,
        ) => {
            input.membership_ref.clone_from(next_membership_ref);
            input.config_epoch = *next_config_epoch;
        }
        _ => return Ok(binding.clone()),
    }
    let value = super::canonical::binding_value(&input, plan.lifecycle_after);
    let binding_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(!binding_ref.is_empty());
    debug_assert_eq!(input.group_id, binding.group_id);
    Ok(binding_from_input(input, binding_ref, plan.lifecycle_after, value))
}

fn validate_application_binding(
    binding: &super::Group,
    plan: &super::PortPlan,
    outcome: &super::Port,
) -> crate::failures::Result<()> {
    let is_plan_bound = plan.binding_ref == binding.binding_ref && plan.lifecycle_before == binding.lifecycle;
    let is_outcome_bound = outcome.plan_ref == plan.plan_ref
        && outcome.request_ref == plan.request_ref
        && outcome.binding_ref == binding.binding_ref;
    if !is_plan_bound || !is_outcome_bound {
        return Err(crate::failures::Failure::invalid_harness(
            "stale or mismatched consistency outcome cannot change group state",
        ));
    }
    Ok(())
}

fn binding_input(binding: &super::Group) -> super::GroupInput {
    super::GroupInput {
        group_id: binding.group_id.clone(),
        extension_id: binding.extension_id.clone(),
        service_id: binding.service_id.clone(),
        service_generation: binding.service_generation,
        application_manifest_ref: binding.application_manifest_ref.clone(),
        engine_algorithm_profile: binding.engine_algorithm_profile.clone(),
        engine_implementation_profile: binding.engine_implementation_profile.clone(),
        membership_ref: binding.membership_ref.clone(),
        config_epoch: binding.config_epoch,
        placement_ref: binding.placement_ref.clone(),
        fencing_ref: binding.fencing_ref.clone(),
        fencing_epoch: binding.fencing_epoch,
        resource_profile_ref: binding.resource_profile_ref.clone(),
        policy_refs: binding.policy_refs.clone(),
        non_claims: binding.non_claims.clone(),
        supported_read_modes: binding.supported_read_modes.clone(),
        max_command_bytes: binding.max_command_bytes,
        max_in_flight_operations: binding.max_in_flight_operations,
    }
}

fn binding_from_input(
    input: super::GroupInput,
    binding_ref: String,
    lifecycle: super::GroupLifecycle,
    value: preserves::IOValue,
) -> super::Group {
    super::Group {
        binding_ref,
        group_id: input.group_id,
        extension_id: input.extension_id,
        service_id: input.service_id,
        service_generation: input.service_generation,
        application_manifest_ref: input.application_manifest_ref,
        engine_algorithm_profile: input.engine_algorithm_profile,
        engine_implementation_profile: input.engine_implementation_profile,
        membership_ref: input.membership_ref,
        config_epoch: input.config_epoch,
        placement_ref: input.placement_ref,
        fencing_ref: input.fencing_ref,
        fencing_epoch: input.fencing_epoch,
        resource_profile_ref: input.resource_profile_ref,
        policy_refs: input.policy_refs,
        non_claims: input.non_claims,
        supported_read_modes: input.supported_read_modes,
        max_command_bytes: input.max_command_bytes,
        max_in_flight_operations: input.max_in_flight_operations,
        lifecycle,
        value,
    }
}
