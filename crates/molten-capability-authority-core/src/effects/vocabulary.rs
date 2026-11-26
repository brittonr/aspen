//! Effect vocabularies and field validation.

use alloc::collections::BTreeSet;

use super::DeclaredEffect;
use super::EffectScope;
use crate::error::AuthorityError;
use crate::error::RefContext;
use crate::error::Result;
use crate::error::Vocabulary;

const EXECUTOR_KINDS: &[&str] = &["native", "steel", "wasm", "adapter", "remote-proxy", "job", "protocol"];
const HANDLER_PROFILES: &[&str] = &[
    super::HANDLER_PROFILE_PRODUCTION,
    super::HANDLER_PROFILE_LOCAL,
    super::HANDLER_PROFILE_MOCK,
    super::HANDLER_PROFILE_CHAOS,
    super::HANDLER_PROFILE_PROFILING,
    super::HANDLER_PROFILE_DRY_RUN,
    super::HANDLER_PROFILE_REPLAY,
];
const DECISIONS: &[&str] = &["pass", "deny"];
const TRANSFERS: &[&str] = &[
    super::TRANSFER_LOCAL_ONLY,
    super::TRANSFER_ATTENUATED_DELEGATION,
    super::TRANSFER_REMOTE_PROXY,
];
const DETERMINISM_CLASSES: &[&str] = &[
    super::EFFECT_DETERMINISM_DETERMINISTIC,
    super::EFFECT_DETERMINISM_NONDETERMINISTIC,
];
const REPLAY_CLASSES: &[&str] = &[
    super::EFFECT_REPLAY_CLASS_RECORDED,
    super::EFFECT_REPLAY_CLASS_RECORD_REQUIRED,
    super::EFFECT_REPLAY_CLASS_COMPATIBLE,
];
const INTEGRATION_KINDS: &[&str] = &[
    super::EFFECT_PROFILE_INTEGRATION_REPLAY,
    super::EFFECT_PROFILE_INTEGRATION_TRANSCRIPT,
    super::EFFECT_PROFILE_INTEGRATION_EVAL_CACHE,
    super::EFFECT_PROFILE_INTEGRATION_JOB_DAG,
    super::EFFECT_PROFILE_INTEGRATION_REMOTE_EXECUTION,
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

fn require_member(value: &str, members: &[&str], vocabulary: Vocabulary) -> Result<()> {
    if members.contains(&value) {
        return Ok(());
    }
    Err(AuthorityError::Unsupported {
        vocabulary,
        value: String::from(value),
    })
}

pub fn validate_effect_id(effect_id: &str) -> Result<()> {
    validate_effect_token(effect_id, "effect id")
}

pub fn validate_operation(operation: &str) -> Result<()> {
    validate_effect_token(operation, "effect operation")
}

pub fn validate_resource_class(resource_class: &str) -> Result<()> {
    validate_effect_token(resource_class, "effect resource class")
}

/// A non-empty token of lowercase ASCII letters, digits, and `-`, `_`, `:`, `/`, `.`.
fn validate_effect_token(value: &str, token: &'static str) -> Result<()> {
    validate_non_empty(value, token)?;
    if !value.chars().all(is_effect_token_character) {
        return Err(AuthorityError::EffectToken {
            token,
            value: String::from(value),
        });
    }
    Ok(())
}

fn is_effect_token_character(character: char) -> bool {
    character.is_ascii_lowercase() || character.is_ascii_digit() || matches!(character, '-' | '_' | ':' | '/' | '.')
}

/// Denies an empty value. Unlike authority fields, effect fields keep surrounding whitespace.
pub fn validate_non_empty(value: &str, field: &'static str) -> Result<()> {
    if value.is_empty() {
        return Err(AuthorityError::Empty { field });
    }
    Ok(())
}

/// Checks that `value` is a canonical content reference for `field`.
pub fn require_ref(value: &str, field: &'static str) -> Result<()> {
    crate::error::require_ref(value, RefContext::Expected(field))
}

pub fn require_optional_ref(value: Option<&str>, field: &'static str) -> Result<()> {
    value.map_or(Ok(()), |value| require_ref(value, field))
}

pub fn validate_refs(refs: &[String], field: &'static str) -> Result<()> {
    crate::error::require_refs(refs.iter().map(String::as_str), RefContext::Expected(field))
}

/// Checks every reference in order, denying the first that is not canonical or repeats.
pub fn validate_unique_refs(refs: &[String], field: &'static str) -> Result<()> {
    let mut seen = BTreeSet::new();
    for value in refs {
        require_ref(value, field)?;
        if !seen.insert(value.as_str()) {
            return Err(AuthorityError::Duplicate {
                field,
                value: value.clone(),
            });
        }
    }
    Ok(())
}

/// A non-empty set of valid, distinct operations.
pub fn validate_operations(operations: &[String]) -> Result<()> {
    if operations.is_empty() {
        return Err(AuthorityError::Denied("effect operation set must not be empty"));
    }
    let mut seen = BTreeSet::new();
    for operation in operations {
        validate_operation(operation)?;
        if !seen.insert(operation.as_str()) {
            return Err(AuthorityError::Duplicate {
                field: "effect operation",
                value: operation.clone(),
            });
        }
    }
    Ok(())
}

/// A non-empty list of valid declared effects with distinct `(effect id, operation)` pairs.
pub fn validate_declared_effects(effects: &[DeclaredEffect]) -> Result<()> {
    if effects.is_empty() {
        return Err(AuthorityError::Denied("effect manifest must declare at least one effect"));
    }
    let mut seen = BTreeSet::new();
    for effect in effects {
        validate_declared_effect(effect)?;
        if !seen.insert((effect.effect_id.as_str(), effect.operation.as_str())) {
            return Err(AuthorityError::DuplicateDeclaredEffect {
                effect_id: effect.effect_id.clone(),
                operation: effect.operation.clone(),
            });
        }
    }
    Ok(())
}

fn validate_declared_effect(effect: &DeclaredEffect) -> Result<()> {
    validate_effect_id(&effect.effect_id)?;
    validate_operation(&effect.operation)?;
    require_ref(&effect.input_schema_ref, "declared effect input schema ref")?;
    require_ref(&effect.output_schema_ref, "declared effect output schema ref")?;
    validate_resource_class(&effect.resource_class)?;
    validate_refs(&effect.capability_refs, "declared effect capability ref")?;
    validate_refs(&effect.evidence_refs, "declared effect evidence ref")
}

pub fn validate_scope(scope: &EffectScope) -> Result<()> {
    require_ref(&scope.run_ref, "effect scope run ref")?;
    require_ref(&scope.session_ref, "effect scope session ref")?;
    require_optional_ref(scope.actor_ref.as_deref(), "effect scope actor ref")?;
    require_optional_ref(scope.turn_ref.as_deref(), "effect scope turn ref")
}
