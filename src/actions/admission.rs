use super::*;

pub fn admit_effect_request(
    manifest_value: &IoValue,
    handler_profile_value: &IoValue,
    request_value: &IoValue,
    evidence_refs: &[String],
) -> Result<EffectBindingReceipt> {
    let receipt = kernel(molten_capability_authority_core::actions::admit_effect_request(
        &packed(manifest_value)?,
        &packed(handler_profile_value)?,
        &packed(request_value)?,
        evidence_refs,
    ))?;
    receipt.try_map_value(|value| shell_value(&value))
}

pub fn validate_handle_for_request(
    handler_value: &IoValue,
    handle_value: &IoValue,
    request: &EffectHandleRequest<'_>,
) -> Result<EffectHandleValidation> {
    kernel(molten_capability_authority_core::actions::validate_handle_for_request(
        &packed(handler_value)?,
        &packed(handle_value)?,
        request,
    ))
}

pub fn attenuated_handle_value(parent_handle_value: &IoValue, input: &HandleAttenuationInput) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::attenuated_handle_value(
        &packed(parent_handle_value)?,
        input,
    ))
}

pub fn admit_handler_profile_for_manifest(
    input: HandlerProfileAdmissionInput,
) -> Result<HandlerProfileAdmissionReceipt> {
    let input = molten_capability_authority_core::actions::HandlerProfileAdmissionInput {
        manifest: packed(&input.manifest)?,
        handler_profile: packed(&input.handler_profile)?,
        supported_effects: input.supported_effects,
        determinism_class: input.determinism_class,
        replay_class: input.replay_class,
        current_policy_ref: input.current_policy_ref,
        current_capability_context_ref: input.current_capability_context_ref,
        evidence_refs: input.evidence_refs,
    };
    let receipt = kernel(molten_capability_authority_core::actions::admit_handler_profile_for_manifest(input))?;
    receipt.try_map_value(|value| shell_value(&value))
}

pub fn bind_effect_profile_replay_evidence(
    input: EffectProfileReplayBindingInput,
) -> Result<EffectProfileReplayBinding> {
    let binding = kernel(molten_capability_authority_core::actions::bind_effect_profile_replay_evidence(input))?;
    binding.try_map_value(|value| shell_value(&value))
}
