use alloc::collections::*;

use super::*;
use crate::actions::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Denies an empty value. Unlike authority fields, effect fields keep surrounding whitespace.
pub fn validate_non_empty(value: &str, field: crate::wire::FieldLabel) -> Result<()> {
    if value.is_empty() {
        return Err(KernelError::Empty { field: field.0 });
    }
    Ok(())
}

pub use crate::denial::expected::require_ref;
pub use crate::denial::expected::validate_refs;

pub fn require_optional_ref(value: Option<&str>, field: &'static str) -> Result<()> {
    value.map_or(Ok(()), |value| require_ref(value, crate::wire::FieldLabel(field)))
}

/// Checks every reference in order, denying the first that is not canonical or repeats.
pub fn validate_unique_refs(refs: &[String], field: &'static str) -> Result<()> {
    let mut seen = BTreeSet::new();
    for value in refs {
        require_ref(value, crate::wire::FieldLabel(field))?;
        if !seen.insert(value.as_str()) {
            return Err(KernelError::Duplicate {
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
        return Err(KernelError::Denied("effect operation set must not be empty"));
    }
    let mut seen = BTreeSet::new();
    for operation in operations {
        validate_operation(operation)?;
        if !seen.insert(operation.as_str()) {
            return Err(KernelError::Duplicate {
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
        return Err(KernelError::Denied("effect manifest must declare at least one effect"));
    }
    let mut seen = BTreeSet::new();
    for effect in effects {
        validate_declared_effect(effect)?;
        if !seen.insert((effect.effect_id.as_str(), effect.operation.as_str())) {
            return Err(KernelError::DuplicateDeclaredEffect {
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
    require_ref(&effect.input_schema_ref, crate::wire::FieldLabel("declared effect input schema ref"))?;
    require_ref(&effect.output_schema_ref, crate::wire::FieldLabel("declared effect output schema ref"))?;
    validate_resource_class(&effect.resource_class)?;
    validate_refs(&effect.capability_refs, "declared effect capability ref")?;
    validate_refs(&effect.evidence_refs, "declared effect evidence ref")
}

pub fn validate_scope(scope: &EffectScope) -> Result<()> {
    require_ref(&scope.run_ref, crate::wire::FieldLabel("effect scope run ref"))?;
    require_ref(&scope.session_ref, crate::wire::FieldLabel("effect scope session ref"))?;
    require_optional_ref(scope.actor_ref.as_deref(), "effect scope actor ref")?;
    require_optional_ref(scope.turn_ref.as_deref(), "effect scope turn ref")
}
