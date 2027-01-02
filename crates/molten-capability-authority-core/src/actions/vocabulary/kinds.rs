use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const EXECUTOR_KINDS: &[&str] = &["native", "steel", "wasm", "adapter", "remote-proxy", "job", "protocol"];
const HANDLER_PROFILES: &[&str] = &[
    crate::actions::HANDLER_PROFILE_PRODUCTION,
    crate::actions::HANDLER_PROFILE_LOCAL,
    crate::actions::HANDLER_PROFILE_MOCK,
    crate::actions::HANDLER_PROFILE_CHAOS,
    crate::actions::HANDLER_PROFILE_PROFILING,
    crate::actions::HANDLER_PROFILE_DRY_RUN,
    crate::actions::HANDLER_PROFILE_REPLAY,
];
const DECISIONS: &[&str] = &["pass", "deny"];
const TRANSFERS: &[&str] = &[
    crate::actions::TRANSFER_LOCAL_ONLY,
    crate::actions::TRANSFER_ATTENUATED_DELEGATION,
    crate::actions::TRANSFER_REMOTE_PROXY,
];
const DETERMINISM_CLASSES: &[&str] = &[
    crate::actions::EFFECT_DETERMINISM_DETERMINISTIC,
    crate::actions::EFFECT_DETERMINISM_NONDETERMINISTIC,
];
const REPLAY_CLASSES: &[&str] = &[
    crate::actions::EFFECT_REPLAY_CLASS_RECORDED,
    crate::actions::EFFECT_REPLAY_CLASS_RECORD_REQUIRED,
    crate::actions::EFFECT_REPLAY_CLASS_COMPATIBLE,
];
const INTEGRATION_KINDS: &[&str] = &[
    crate::actions::EFFECT_PROFILE_INTEGRATION_REPLAY,
    crate::actions::EFFECT_PROFILE_INTEGRATION_TRANSCRIPT,
    crate::actions::EFFECT_PROFILE_INTEGRATION_EVAL_CACHE,
    crate::actions::EFFECT_PROFILE_INTEGRATION_JOB_DAG,
    crate::actions::EFFECT_PROFILE_INTEGRATION_REMOTE_EXECUTION,
];

pub fn validate_executor_kind(executor_kind: &str) -> Result<()> {
    require_member(executor_kind, EXECUTOR_KINDS, Vocabulary::EffectExecutorKind)
}

pub fn validate_handler_profile(profile: &str) -> Result<()> {
    require_member(profile, HANDLER_PROFILES, Vocabulary::EffectHandlerProfile)
}

pub fn validate_decision(decision: &str) -> Result<()> {
    require_member(decision, DECISIONS, Vocabulary::EffectDecision)
}

pub fn validate_transfer(transfer: &str) -> Result<()> {
    require_member(transfer, TRANSFERS, Vocabulary::EffectTransferPolicy)
}

pub fn validate_effect_determinism_class(value: &str) -> Result<()> {
    require_member(value, DETERMINISM_CLASSES, Vocabulary::EffectDeterminismClass)
}

pub fn validate_effect_replay_class(value: &str) -> Result<()> {
    require_member(value, REPLAY_CLASSES, Vocabulary::EffectReplayClass)
}

pub fn validate_effect_profile_integration_kind(value: &str) -> Result<()> {
    require_member(value, INTEGRATION_KINDS, Vocabulary::EffectProfileIntegrationKind)
}

pub fn validate_effect_id(effect_id: &str) -> Result<()> {
    validate_effect_token(effect_id, crate::wire::FieldLabel("effect id"))
}

pub fn validate_operation(operation: &str) -> Result<()> {
    validate_effect_token(operation, crate::wire::FieldLabel("effect operation"))
}

pub fn validate_resource_class(resource_class: &str) -> Result<()> {
    validate_effect_token(resource_class, crate::wire::FieldLabel("effect resource class"))
}

/// A non-empty token of lowercase ASCII letters, digits, and `-`, `_`, `:`, `/`, `.`.
fn validate_effect_token(value: &str, token: crate::wire::FieldLabel) -> Result<()> {
    validate_non_empty(value, token)?;
    if !value.chars().all(is_effect_token_character) {
        return Err(KernelError::EffectToken {
            token: token.0,
            value: String::from(value),
        });
    }
    Ok(())
}

fn is_effect_token_character(character: char) -> bool {
    character.is_ascii_lowercase() || character.is_ascii_digit() || matches!(character, '-' | '_' | ':' | '/' | '.')
}
