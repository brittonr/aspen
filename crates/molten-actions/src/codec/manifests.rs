use crate::*;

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
