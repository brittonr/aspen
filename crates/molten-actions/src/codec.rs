use super::*;

pub fn effect_manifest_value(input: &EffectManifestInput) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::effect_manifest_value(input))
}

pub fn parse_effect_manifest(value: &IoValue) -> Result<EffectManifest> {
    parse(value, molten_capability_authority_core::actions::parse_effect_manifest)?.try_map_value(|_| Ok(value.clone()))
}

pub fn handler_profile_value(input: &HandlerProfileInput) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::handler_profile_value(input))
}

pub fn parse_handler_profile(value: &IoValue) -> Result<HandlerProfile> {
    parse(value, molten_capability_authority_core::actions::parse_handler_profile)?.try_map_value(|_| Ok(value.clone()))
}

pub fn effect_request_value(input: &EffectRequestInput) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::effect_request_value(input))
}

pub fn parse_effect_request(value: &IoValue) -> Result<EffectRequest> {
    parse(value, molten_capability_authority_core::actions::parse_effect_request)?.try_map_value(|_| Ok(value.clone()))
}

pub fn effect_response_value(input: &EffectResponseInput) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::effect_response_value(input))
}

pub fn parse_effect_response(value: &IoValue) -> Result<EffectResponse> {
    parse(value, molten_capability_authority_core::actions::parse_effect_response)?.try_map_value(|_| Ok(value.clone()))
}

pub fn effect_binding_receipt_value(input: &EffectBindingReceiptInput) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::effect_binding_receipt_value(input))
}

pub fn parse_effect_binding_receipt(value: &IoValue) -> Result<EffectBindingReceipt> {
    parse(value, molten_capability_authority_core::actions::parse_effect_binding_receipt)?
        .try_map_value(|_| Ok(value.clone()))
}

pub fn handler_binding_value(input: &HandlerBindingInput) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::handler_binding_value(input))
}

pub fn parse_handler_binding(value: &IoValue) -> Result<HandlerBinding> {
    parse(value, molten_capability_authority_core::actions::parse_handler_binding)?.try_map_value(|_| Ok(value.clone()))
}

pub fn effect_handle_value(input: &EffectHandleInput) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::effect_handle_value(input))
}

pub fn parse_effect_handle(value: &IoValue) -> Result<EffectHandle> {
    parse(value, molten_capability_authority_core::actions::parse_effect_handle)?.try_map_value(|_| Ok(value.clone()))
}

pub fn compound_handler_profile_value(input: &CompoundHandlerProfileInput) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::compound_handler_profile_value(input))
}

pub fn parse_compound_handler_profile(value: &IoValue) -> Result<CompoundHandlerProfile> {
    parse(value, molten_capability_authority_core::actions::parse_compound_handler_profile)?
        .try_map_value(|_| Ok(value.clone()))
}

pub fn dynamic_operation_record_value(input: &DynamicOperationRecordInput) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::dynamic_operation_record_value(input))
}

pub fn parse_dynamic_operation_record(value: &IoValue) -> Result<DynamicOperationRecord> {
    parse(value, molten_capability_authority_core::actions::parse_dynamic_operation_record)?
        .try_map_value(|_| Ok(value.clone()))
}

pub fn handle_cleanup_receipt_value(
    handle_ref: &str,
    action: &str,
    live_usability: LiveUsability,
    artifact_retention: ArtifactRetention,
    evidence_refs: &[String],
) -> Result<IoValue> {
    build(molten_capability_authority_core::actions::handle_cleanup_receipt_value(
        handle_ref,
        action,
        live_usability,
        artifact_retention,
        evidence_refs,
    ))
}

pub fn parse_handle_cleanup_receipt(value: &IoValue) -> Result<HandleCleanupReceipt> {
    parse(value, molten_capability_authority_core::actions::parse_handle_cleanup_receipt)?
        .try_map_value(|_| Ok(value.clone()))
}

pub fn parse_handler_profile_admission_receipt(value: &IoValue) -> Result<HandlerProfileAdmissionReceipt> {
    parse(value, molten_capability_authority_core::actions::parse_handler_profile_admission_receipt)?
        .try_map_value(|_| Ok(value.clone()))
}

pub fn parse_effect_profile_replay_binding(value: &IoValue) -> Result<EffectProfileReplayBinding> {
    parse(value, molten_capability_authority_core::actions::parse_effect_profile_binding)?
        .try_map_value(|_| Ok(value.clone()))
}
