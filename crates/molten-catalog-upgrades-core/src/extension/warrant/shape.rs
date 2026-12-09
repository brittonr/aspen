//! Capability grant inputs and parsed grants.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginCapabilityGrantAttenuationInput<'a> {
    pub delegated_scope: &'a str,
    pub current_delegation_depth: u64,
    pub max_delegation_depth: u64,
    pub budget_refs: &'a [String],
    pub valid_from_turn: u64,
    pub valid_until_turn: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginCapabilityGrantInput<'a> {
    pub plugin_ref: &'a str,
    pub plugin_id: &'a str,
    pub manifest_ref: &'a str,
    pub extension_contract_ref: Option<&'a str>,
    pub hostcall_descriptor_ref: &'a str,
    pub operation: &'a str,
    pub input_schema_ref: &'a str,
    pub output_schema_ref: &'a str,
    pub resource_refs: &'a [String],
    pub resource_scope: &'a str,
    pub effect_manifest_refs: &'a [String],
    pub effect_receipt_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub issuer_ref: &'a str,
    pub proof_refs: &'a [String],
    pub attenuation: PluginCapabilityGrantAttenuationInput<'a>,
    pub revocation_refs: &'a [String],
    pub revoked: bool,
    pub replay_class: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCapabilityGrantAttenuation {
    pub delegated_scope: String,
    pub current_delegation_depth: u64,
    pub max_delegation_depth: u64,
    pub budget_refs: Vec<String>,
    pub valid_from_turn: u64,
    pub valid_until_turn: u64,
}

/// The identity of a parsed capability grant: only a grant parser constructs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityGrantRef {
    value: String,
}

impl CapabilityGrantRef {
    pub(crate) fn new(value: String) -> Self {
        Self { value }
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCapabilityGrant {
    pub grant_ref: String,
    pub typed_ref: CapabilityGrantRef,
    pub plugin_ref: String,
    pub plugin_id: String,
    pub manifest_ref: String,
    pub extension_contract_ref: Option<String>,
    pub hostcall_descriptor_ref: String,
    pub operation: String,
    pub input_schema_ref: String,
    pub output_schema_ref: String,
    pub resource_refs: Vec<String>,
    pub resource_scope: String,
    pub effect_manifest_refs: Vec<String>,
    pub effect_receipt_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub issuer_ref: String,
    pub proof_refs: Vec<String>,
    pub attenuation: PluginCapabilityGrantAttenuation,
    pub revocation_refs: Vec<String>,
    pub revoked: bool,
    pub replay_class: String,
    pub value: PackedValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginReferenceRole {
    CapabilityGrant,
    OtherArtifact,
}
