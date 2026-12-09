//! Field, vocabulary and bound checks shared by every registry value and consensus input.

/// Every control-registry operation, which is also the command schema that admits it.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
const CONTROL_REGISTRY_OPERATIONS: &[&str] = &[
    "install-protocol",
    "set-artifact-name",
    "set-policy-version",
    "set-capability-version",
    "set-receipt-index",
    "set-coordination-state",
    "remove",
];
const CONTROL_REGISTRY_NAMESPACES: &[&str] = &["protocol", "artifact-name", "policy", "capability", "receipt-index"];
const COORDINATION_NAMESPACE_PREFIX: &str = "coordination:";
const ENGINE_DECISIONS: &[&str] = &["pass", "deny", "diagnostic"];

pub(crate) fn validate_non_empty(value: &str, label: &'static str) -> super::denial::Result<()> {
    if value.is_empty() {
        return Err(super::denial::RegistryError::EmptyField { label });
    }
    Ok(())
}

pub(crate) fn validate_refs(refs: &[String], label: &'static str) -> super::denial::Result<()> {
    ensure_count_at_most(refs.len(), super::MAX_RAFT_REFS, label)?;
    refs.iter().try_for_each(|reference| require_ref(reference, label))
}

pub(crate) fn require_ref(reference: &str, label: &'static str) -> super::denial::Result<()> {
    molten_preserves_core::identity::validate_ref(reference).map_err(|issue| super::denial::RegistryError::ContentRef {
        label,
        value: reference.to_owned(),
        issue,
    })
}

pub(crate) fn require_optional_ref(reference: Option<&str>, label: &'static str) -> super::denial::Result<()> {
    reference.map_or(Ok(()), |value| require_ref(value, label))
}

pub(crate) fn ensure_count_at_most(actual: usize, maximum: usize, label: &str) -> super::denial::Result<()> {
    Ok(molten_preserves_core::bounded::ensure_count_at_most(actual, maximum, label)?)
}

pub(crate) fn validate_group_id(group_id: &str) -> super::denial::Result<()> {
    if !group_id.starts_with("raft:") {
        return Err(super::denial::RegistryError::GroupIdPrefix {
            group_id: group_id.to_owned(),
        });
    }
    validate_non_empty(group_id, "raft group id")
}

pub(crate) fn validate_client_session(client_session: &str) -> super::denial::Result<()> {
    validate_non_empty(client_session, "raft client session")
}

pub(crate) fn validate_operation(operation: &str) -> super::denial::Result<()> {
    if CONTROL_REGISTRY_OPERATIONS.contains(&operation) {
        return Ok(());
    }
    Err(unsupported("control registry operation", operation))
}

pub(crate) fn is_coordination_namespace(namespace: &str) -> bool {
    namespace.starts_with(COORDINATION_NAMESPACE_PREFIX)
}

pub(crate) fn validate_namespace(namespace: &str) -> super::denial::Result<()> {
    if CONTROL_REGISTRY_NAMESPACES.contains(&namespace) || is_coordination_namespace(namespace) {
        return Ok(());
    }
    Err(unsupported("control registry namespace", namespace))
}

pub(crate) fn validate_command_schema_list(command_schemas: &[String]) -> super::denial::Result<()> {
    ensure_count_at_most(command_schemas.len(), super::MAX_RAFT_COMMANDS, "raft command schemas")?;
    match command_schemas.iter().find(|schema| !allowed_command_schemas().contains(&schema.as_str())) {
        Some(schema) => Err(unsupported("raft command schema", schema)),
        None => Ok(()),
    }
}

/// The command schemas a control-registry manifest may admit.
pub fn allowed_command_schemas() -> &'static [&'static str] {
    CONTROL_REGISTRY_OPERATIONS
}

/// The command schema that admits `operation`, or `unknown`.
pub(crate) fn operation_schema(operation: &str) -> &'static str {
    CONTROL_REGISTRY_OPERATIONS
        .iter()
        .find(|schema| **schema == operation)
        .copied()
        .unwrap_or("unknown")
}

pub(crate) fn validate_read_mode(read_mode: &str) -> super::denial::Result<()> {
    if read_mode == super::READ_MODE_READ_INDEX {
        return Ok(());
    }
    Err(unsupported("raft read mode", read_mode))
}

pub(crate) fn validate_read_consistency_mode(read_consistency_mode: &str) -> super::denial::Result<()> {
    match read_consistency_mode {
        crate::vocab::READ_CONSISTENCY_LINEARIZABLE
        | crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED
        | crate::vocab::READ_CONSISTENCY_LOCAL_STALE => Ok(()),
        _ => Err(unsupported("raft read consistency mode", read_consistency_mode)),
    }
}

pub(crate) fn validate_read_consistency_support(values: &[String]) -> super::denial::Result<()> {
    ensure_count_at_most(values.len(), super::MAX_RAFT_COMMANDS, "raft read consistency modes")?;
    if values.is_empty() {
        return Err(super::denial::RegistryError::Denied("engine profile must declare a read consistency mode"));
    }
    values.iter().try_for_each(|value| validate_read_consistency_mode(value))
}

pub(crate) fn validate_caveats(caveats: &[String]) -> super::denial::Result<()> {
    ensure_count_at_most(caveats.len(), super::MAX_RAFT_REFS, "consensus caveats")?;
    if caveats.is_empty() {
        return Err(super::denial::RegistryError::Denied("consensus profile requires explicit fault-model caveats"));
    }
    caveats.iter().try_for_each(|caveat| validate_non_empty(caveat, "consensus caveat"))
}

pub(crate) fn validate_string_items(values: &[String], label: &'static str) -> super::denial::Result<()> {
    ensure_count_at_most(values.len(), super::MAX_RAFT_REFS, label)?;
    if values.is_empty() {
        return Err(super::denial::RegistryError::EmptyList { label });
    }
    values.iter().try_for_each(|value| validate_non_empty(value, label))
}

pub(crate) fn validate_diagnostic_strings(values: &[String], label: &'static str) -> super::denial::Result<()> {
    ensure_count_at_most(values.len(), super::MAX_RAFT_DIAGNOSTICS, label)?;
    values.iter().try_for_each(|value| validate_non_empty(value, label))
}

pub(crate) fn validate_decision(value: &str) -> super::denial::Result<()> {
    if ENGINE_DECISIONS.contains(&value) {
        return Ok(());
    }
    Err(unsupported("consensus engine decision", value))
}

pub(crate) fn validate_algorithm_name(value: &str) -> super::denial::Result<()> {
    match value {
        super::CONSENSUS_PROFILE_RAFT | super::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL => Ok(()),
        _ => Err(unsupported("consensus algorithm profile", value)),
    }
}

pub(crate) fn unsupported(subject: &'static str, value: &str) -> super::denial::RegistryError {
    super::denial::RegistryError::Unsupported {
        subject,
        value: value.to_owned(),
    }
}
