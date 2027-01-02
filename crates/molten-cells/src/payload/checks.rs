use super::*;

pub(crate) fn validate_admission(admission: &Admission) -> Result<()> {
    require_ref(&admission.actor_ref, molten_preserves_shell::FieldLabel("typed storage actor ref"))?;
    require_ref(&admission.capability_ref, molten_preserves_shell::FieldLabel("typed storage capability ref"))?;
    require_ref(&admission.policy_ref, molten_preserves_shell::FieldLabel("typed storage policy ref"))?;
    if admission.resource_refs.is_empty() {
        return Err(Failure::invalid_harness("typed storage admission requires at least one resource ref"));
    }
    validate_refs(&admission.resource_refs, "typed storage resource ref")?;
    validate_refs(&admission.evidence_refs, "typed storage admission evidence ref")
}

pub(crate) fn validate_namespace_key(slot: KeySlot<'_>) -> Result<()> {
    validate_namespace(slot.namespace)?;
    if slot.key.is_empty() {
        return Err(Failure::invalid_harness("typed storage key must not be empty"));
    }
    Ok(())
}

pub(crate) fn validate_namespace(namespace: &str) -> Result<()> {
    if namespace.is_empty() {
        return Err(Failure::invalid_harness("typed storage namespace must not be empty"));
    }
    if namespace.chars().any(char::is_whitespace) {
        return Err(Failure::invalid_harness("typed storage namespace must not contain whitespace"));
    }
    Ok(())
}

pub(crate) fn validate_operations(operations: &[String]) -> Result<()> {
    if operations.is_empty() {
        return Err(Failure::invalid_harness("storage effect manifest operations must not be empty"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for operation in operations {
        validate_operation(operation)?;
        if !seen.insert(operation.as_str()) {
            return Err(Failure::invalid_harness(format!("duplicate storage operation {operation}")));
        }
    }
    Ok(())
}

pub(crate) fn validate_operation(operation: &str) -> Result<()> {
    molten_preserves_shell::validate_vocabulary(
        operation,
        &["put", "get", "verify", "migrate"],
        molten_preserves_shell::FieldLabel("typed storage operation"),
    )
}

pub(crate) fn validate_transformer_kind(kind: &str) -> Result<()> {
    molten_preserves_shell::validate_vocabulary(
        kind,
        &["identity", "schema-rename"],
        molten_preserves_shell::FieldLabel("typed storage migration transformer kind"),
    )
}

pub(crate) fn validate_migration_mode(mode: &str) -> Result<()> {
    molten_preserves_shell::validate_vocabulary(
        mode,
        &["explicit", "lazy-on-read", "batch"],
        molten_preserves_shell::FieldLabel("typed storage migration mode"),
    )
}

pub(crate) fn push_bounded<T>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    label: &str,
) -> Result<()> {
    molten_preserves_shell::push_bounded(values, value, maximum, label)
}
