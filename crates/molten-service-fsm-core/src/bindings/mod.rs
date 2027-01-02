//! The pure node config and adapter-binding builders.
//!
//! Parsing a node config, starting the node runtime and every receipt it writes stay in the
//! `molten` shell's `node_runtime`; this module owns only the canonical config value and the
//! adapter bindings it names.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The adapters a node runtime starts, in their canonical order.
pub const REQUIRED_RUNTIME_ADAPTERS: &[&str] = &[
    "ledger",
    "registry",
    "chunks",
    "storage",
    "cache",
    "remote-dataspace",
    "services",
    "jobs",
    "coordination",
    "plugin-host",
    "catalog-mcp",
    "control",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeAdapterBinding {
    pub name: String,
    pub profile_ref: String,
}

#[derive(Debug, Clone, Copy)]
pub struct ConfigValueInput<'a> {
    pub identity_ref: &'a str,
    pub state_root_ref: &'a str,
    pub adapters: &'a [NodeAdapterBinding],
    pub policy_refs: &'a [String],
    pub capability_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub effect_profile_refs: &'a [String],
}

/// Borrowed name and profile reference validated by [`node_adapter_binding`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeAdapterBindingInput<'a> {
    pub name: &'a str,
    pub profile_ref: &'a str,
}

/// A named adapter bound to its canonical profile ref.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn node_adapter_binding(input: NodeAdapterBindingInput<'_>) -> Result<NodeAdapterBinding> {
    validate_adapter_name(input.name)?;
    validate_ref(input.profile_ref, molten_preserves_core::view::FieldLabel("node adapter profile ref"))?;
    Ok(NodeAdapterBinding {
        name: input.name.to_string(),
        profile_ref: input.profile_ref.to_string(),
    })
}

/// The canonical `<node-config-v1 ...>` value of an explicit node config.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn node_config_value(input: &ConfigValueInput<'_>) -> Result<PackedValue> {
    let label = molten_preserves_core::view::FieldLabel;
    validate_ref(input.identity_ref, label("node config identity ref"))?;
    validate_ref(input.state_root_ref, label("node config state root ref"))?;
    if input.adapters.is_empty() {
        return Err(config_error("node config requires explicit adapter profiles"));
    }
    validate_refs(input.policy_refs, label("node config policy ref"))?;
    validate_refs(input.capability_refs, label("node config capability ref"))?;
    validate_refs(input.resource_refs, label("node config resource ref"))?;
    validate_refs(input.effect_profile_refs, label("node config effect profile ref"))?;
    debug_assert!(!input.adapters.is_empty());
    debug_assert!(!input.identity_ref.is_empty());
    Ok(record("node-config-v1", vec![
        string(NODE_CONFIG_SCHEMA),
        record("node-id", vec![string(input.identity_ref)]),
        record("state-root", vec![string(input.state_root_ref)]),
        record("adapters", vec![sequence(input.adapters.iter().map(adapter_binding_value).collect())]),
        record("policy", vec![refs_sequence(input.policy_refs)]),
        record("capability", vec![refs_sequence(input.capability_refs)]),
        record("resource", vec![refs_sequence(input.resource_refs)]),
        record("effects", vec![refs_sequence(input.effect_profile_refs)]),
        // Descriptive labels for the config shape validated above, not an independent authority audit.
        checks_value(&[
            ("explicit-state-root", "pass"),
            ("explicit-adapter-profiles", "pass"),
            ("no-ambient-authority", "pass"),
        ]),
    ]))
}

/// Denies an empty adapter name or one outside ASCII alphanumerics, `-` and `_`.
pub fn validate_adapter_name(name: &str) -> Result<()> {
    validate_non_empty(name, molten_preserves_core::view::FieldLabel("node adapter name"))?;
    if name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') {
        Ok(())
    } else {
        Err(config_error(format!("node adapter name {name} must use ascii alphanumeric, '-', or '_'")))
    }
}

fn adapter_binding_value(binding: &NodeAdapterBinding) -> PackedValue {
    record("adapter", vec![string(&binding.name), string(&binding.profile_ref)])
}

fn validate_ref(value_ref: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    validate_non_empty(value_ref, field)?;
    validate_content_ref(value_ref).map_err(|error| {
        config_error(format!("{} must be a canonical blake3 content ref: {}", field.as_str(), error.shell_display()))
    })
}

fn validate_refs(refs: &[String], field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    refs.iter().try_for_each(|value_ref| validate_ref(value_ref, field))
}

fn validate_non_empty(value: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    if value.is_empty() {
        Err(config_error(format!("{} cannot be empty", field.as_str())))
    } else {
        Ok(())
    }
}

fn config_error(message: impl Into<String>) -> KernelError {
    KernelError::NodeConfig(message.into())
}

#[cfg(test)]
mod tests;
