//! Protocol manifest inputs and the registries that number their roles, labels, and payloads.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadInput {
    pub tag: String,
    pub schema_ref: String,
}

/// One communication step: `from_role` sends `label` carrying `payload_tag` to `to_role`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommInput {
    pub from_role: String,
    pub to_role: String,
    pub label: String,
    pub payload_tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchInput {
    pub label: String,
    pub steps: Vec<CommInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceInput {
    pub decider: String,
    pub branches: Vec<BranchInput>,
}

/// A declared payload with its position in the payload registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadSpec {
    pub tag: String,
    pub schema_ref: String,
    pub payload_id: u32,
}

/// A protocol's global behavior: a linear script, or one choice between linear branches.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GlobalScript {
    Script(Vec<CommInput>),
    Choice(ChoiceInput),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryEntry {
    pub name: String,
    pub id: u32,
}

/// Roles, labels, and payload tags numbered in manifest order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolRegistries {
    pub roles: Vec<RegistryEntry>,
    pub labels: Vec<RegistryEntry>,
    pub payloads: Vec<RegistryEntry>,
}

/// The registries of a manifest's roles, labels, and payloads.
pub fn build_registries(roles: &[String], labels: &[String], payloads: &[PayloadSpec]) -> Result<SymbolRegistries> {
    let payload_tags = payloads.iter().map(|payload| payload.tag.clone()).collect::<Vec<_>>();
    Ok(SymbolRegistries {
        roles: registry_entries(roles, "protocol roles")?,
        labels: registry_entries(labels, "protocol labels")?,
        payloads: registry_entries(&payload_tags, "protocol payloads")?,
    })
}

fn registry_entries(names: &[String], label: &str) -> Result<Vec<RegistryEntry>> {
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: names.len(),
            maximum: crate::rules::MAX_PROTOCOL_ITEMS,
        },
        label,
    )?;
    let mut entries = Vec::with_capacity(names.len());
    for (index, name) in names.iter().enumerate() {
        entries.push(RegistryEntry {
            name: name.clone(),
            id: u32::try_from(index)
                .map_err(|error| KernelError::artifact(format!("protocol registry id overflow: {error}")))?,
        });
    }
    Ok(entries)
}

/// The id registered for `name`.
pub fn registry_id(
    entries: &[RegistryEntry],
    name: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<u32> {
    entries
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| entry.id)
        .ok_or_else(|| KernelError::artifact(format!("missing {} registry entry {name}", label.as_str())))
}

/// The name registered under `id`.
pub fn registry_name(entries: &[RegistryEntry], id: u32, label: &str) -> Result<String> {
    entries
        .iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.name.clone())
        .ok_or_else(|| KernelError::artifact(format!("missing {label} registry id {id}")))
}
