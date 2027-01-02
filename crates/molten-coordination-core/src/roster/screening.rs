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

#[derive(Clone, Copy)]
pub(crate) struct RegistryLabel(pub(crate) &'static str);

#[derive(Clone, Copy)]
pub(crate) struct CountLimit {
    pub(crate) actual: usize,
    pub(crate) maximum: usize,
}

pub(crate) fn validate_non_empty(value: &str, label: RegistryLabel) -> super::denial::Result<()> {
    if value.is_empty() {
        return Err(super::denial::RegistryError::EmptyField { label: label.0 });
    }
    Ok(())
}

pub(crate) fn validate_refs(refs: &[String], label: &'static str) -> super::denial::Result<()> {
    ensure_count_at_most(
        CountLimit {
            actual: refs.len(),
            maximum: super::MAX_RAFT_REFS,
        },
        label,
    )?;
    refs.iter().try_for_each(|reference| require_ref(reference, RegistryLabel(label)))
}

pub(crate) fn require_ref(reference: &str, label: RegistryLabel) -> super::denial::Result<()> {
    molten_preserves_core::identity::validate_ref(reference).map_err(|issue| super::denial::RegistryError::ContentRef {
        label: label.0,
        value: reference.to_owned(),
        issue,
    })
}

pub(crate) fn require_optional_ref(reference: Option<&str>, label: &'static str) -> super::denial::Result<()> {
    reference.map_or(Ok(()), |value| require_ref(value, RegistryLabel(label)))
}

pub(crate) fn ensure_count_at_most(limit: CountLimit, label: &str) -> super::denial::Result<()> {
    Ok(molten_preserves_core::bounded::ensure_count_at_most(limit.actual, limit.maximum, label)?)
}

pub(crate) fn validate_group_id(group_id: &str) -> super::denial::Result<()> {
    if !group_id.starts_with("raft:") {
        return Err(super::denial::RegistryError::GroupIdPrefix {
            group_id: group_id.to_owned(),
        });
    }
    validate_non_empty(group_id, RegistryLabel("raft group id"))
}

pub(crate) fn validate_client_session(client_session: &str) -> super::denial::Result<()> {
    validate_non_empty(client_session, RegistryLabel("raft client session"))
}

pub(crate) fn validate_operation(operation: &str) -> super::denial::Result<()> {
    if CONTROL_REGISTRY_OPERATIONS.contains(&operation) {
        return Ok(());
    }
    Err(unsupported(RegistryLabel("control registry operation"), operation))
}

pub(crate) fn is_control_namespace(namespace: &str) -> bool {
    namespace.starts_with(COORDINATION_NAMESPACE_PREFIX)
}

pub(crate) fn validate_namespace(namespace: &str) -> super::denial::Result<()> {
    if CONTROL_REGISTRY_NAMESPACES.contains(&namespace) || is_control_namespace(namespace) {
        return Ok(());
    }
    Err(unsupported(RegistryLabel("control registry namespace"), namespace))
}

pub(crate) fn validate_command_schema_list(command_schemas: &[String]) -> super::denial::Result<()> {
    ensure_count_at_most(
        CountLimit {
            actual: command_schemas.len(),
            maximum: super::MAX_RAFT_COMMANDS,
        },
        "raft command schemas",
    )?;
    match command_schemas.iter().find(|schema| !allowed_command_schemas().contains(&schema.as_str())) {
        Some(schema) => Err(unsupported(RegistryLabel("raft command schema"), schema)),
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
    Err(unsupported(RegistryLabel("raft read mode"), read_mode))
}

pub(crate) fn validate_read_consistency_mode(read_consistency_mode: &str) -> super::denial::Result<()> {
    match read_consistency_mode {
        crate::vocab::READ_CONSISTENCY_LINEARIZABLE
        | crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED
        | crate::vocab::READ_CONSISTENCY_LOCAL_STALE => Ok(()),
        _ => Err(unsupported(RegistryLabel("raft read consistency mode"), read_consistency_mode)),
    }
}

pub(crate) fn validate_read_consistency_support(values: &[String]) -> super::denial::Result<()> {
    ensure_count_at_most(
        CountLimit {
            actual: values.len(),
            maximum: super::MAX_RAFT_COMMANDS,
        },
        "raft read consistency modes",
    )?;
    if values.is_empty() {
        return Err(super::denial::RegistryError::Denied("engine profile must declare a read consistency mode"));
    }
    values.iter().try_for_each(|value| validate_read_consistency_mode(value))
}

pub(crate) fn validate_caveats(caveats: &[String]) -> super::denial::Result<()> {
    ensure_count_at_most(
        CountLimit {
            actual: caveats.len(),
            maximum: super::MAX_RAFT_REFS,
        },
        "consensus caveats",
    )?;
    if caveats.is_empty() {
        return Err(super::denial::RegistryError::Denied("consensus profile requires explicit fault-model caveats"));
    }
    caveats.iter().try_for_each(|caveat| validate_non_empty(caveat, RegistryLabel("consensus caveat")))
}

pub(crate) fn validate_string_items(values: &[String], label: &'static str) -> super::denial::Result<()> {
    ensure_count_at_most(
        CountLimit {
            actual: values.len(),
            maximum: super::MAX_RAFT_REFS,
        },
        label,
    )?;
    if values.is_empty() {
        return Err(super::denial::RegistryError::EmptyList { label });
    }
    values.iter().try_for_each(|value| validate_non_empty(value, RegistryLabel(label)))
}

pub(crate) fn validate_diagnostic_strings(values: &[String], label: &'static str) -> super::denial::Result<()> {
    ensure_count_at_most(
        CountLimit {
            actual: values.len(),
            maximum: super::MAX_RAFT_DIAGNOSTICS,
        },
        label,
    )?;
    values.iter().try_for_each(|value| validate_non_empty(value, RegistryLabel(label)))
}

pub(crate) fn validate_decision(value: &str) -> super::denial::Result<()> {
    if ENGINE_DECISIONS.contains(&value) {
        return Ok(());
    }
    Err(unsupported(RegistryLabel("consensus engine decision"), value))
}

pub(crate) fn validate_algorithm_name(value: &str) -> super::denial::Result<()> {
    match value {
        super::CONSENSUS_PROFILE_RAFT | super::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL => Ok(()),
        _ => Err(unsupported(RegistryLabel("consensus algorithm profile"), value)),
    }
}

pub(crate) fn unsupported(subject: RegistryLabel, value: &str) -> super::denial::RegistryError {
    super::denial::RegistryError::Unsupported {
        subject: subject.0,
        value: value.to_owned(),
    }
}
