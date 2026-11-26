
#[cfg(test)]
use molten_capability_authority_core::effects::EFFECT_PROFILE_INTEGRATION_EVAL_CACHE;
use molten_capability_authority_core::effects::declared_effect_for_request;
use molten_capability_authority_core::effects::effect_profile_replay_binding_diagnostics;
use molten_capability_authority_core::effects::missing_capability_diagnostics;
use molten_capability_authority_core::effects::HANDLER_PROFILE_ADMISSION_CHECKS;
use molten_capability_authority_core::effects::EFFECT_PROFILE_REPLAY_BINDING_CHECKS;

fn validate_transfer(transfer: &str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_transfer(transfer))
}

fn validate_refs(refs: &[String], field: &'static str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_refs(refs, field))
}

fn validate_unique_refs(refs: &[String], field: &'static str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_unique_refs(refs, field))
}

fn validate_operation_subset(parent: &[String], child: &[String]) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_operation_subset(parent, child))
}

fn validate_scope_narrows(parent: &EffectScope, child: &EffectScope) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_scope_narrows(parent, child))
}

fn validate_transfer_attenuation(parent: &str, child: &str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_transfer_attenuation(parent, child))
}

fn validate_expiry_attenuation(parent_expiry: Option<u64>, child_expiry: Option<u64>) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_expiry_attenuation(parent_expiry, child_expiry))
}

fn validate_handle_validity(not_before: Option<u64>, expires_at: Option<u64>) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_handle_validity(not_before, expires_at))
}

fn validate_non_empty(value: &str, field: &'static str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_non_empty(value, field))
}

fn validate_declared_effects(effects: &[DeclaredEffect]) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_declared_effects(effects))
}

fn validate_operations(operations: &[String]) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_operations(operations))
}

fn validate_effect_id(effect_id: &str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_effect_id(effect_id))
}

fn validate_operation(operation: &str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_operation(operation))
}

fn validate_executor_kind(executor_kind: &str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_executor_kind(executor_kind))
}

fn validate_handler_profile(profile: &str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_handler_profile(profile))
}

fn validate_decision(decision: &str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_decision(decision))
}

fn validate_scope(scope: &EffectScope) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_scope(scope))
}

fn validate_effect_determinism_class(value: &str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_effect_determinism_class(value))
}

fn validate_effect_replay_class(value: &str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_effect_replay_class(value))
}

fn validate_effect_profile_integration_kind(value: &str) -> Result<()> {
    kernel(molten_capability_authority_core::effects::validate_effect_profile_integration_kind(value))
}

fn validate_parsed_handle_for_request(
    handler: &HandlerBinding,
    handle: &EffectHandle,
    request: &EffectHandleRequest<'_>,
) -> Result<EffectHandleValidation> {
    kernel(molten_capability_authority_core::effects::validate_parsed_handle_for_request(handler, handle, request))
}

fn handler_profile_admission_check_names() -> Vec<String> {
    HANDLER_PROFILE_ADMISSION_CHECKS.iter().map(|check| (*check).to_string()).collect()
}

fn effect_profile_replay_binding_check_names() -> Vec<String> {
    EFFECT_PROFILE_REPLAY_BINDING_CHECKS.iter().map(|check| (*check).to_string()).collect()
}
