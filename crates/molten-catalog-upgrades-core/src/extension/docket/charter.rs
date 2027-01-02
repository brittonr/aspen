//! Plugin manifests: admission of the declared artifact, host ABI, lifecycle callbacks, effects,
//! hostcalls, schemas, policy, resources, supply chain, and contract refs, and the plugin identity
//! they bind.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::extension::vocab::*;
use crate::extension::wire::emit::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginManifestInput<'a> {
    pub plugin_id: &'a str,
    pub artifact_ref: &'a str,
    pub abi: &'a str,
    pub lifecycle_callbacks: &'a [String],
    pub effect_manifest_refs: &'a [String],
    pub hostcall_refs: &'a [String],
    pub schema_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub supply_chain_refs: &'a [String],
    pub extension_contract_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginManifest {
    pub manifest_ref: String,
    pub plugin_ref: String,
    pub plugin_id: String,
    pub artifact_ref: String,
    pub abi: String,
    pub lifecycle_callbacks: Vec<String>,
    pub effect_manifest_refs: Vec<String>,
    pub hostcall_refs: Vec<String>,
    pub schema_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub supply_chain_refs: Vec<String>,
    pub extension_contract_refs: Vec<String>,
    pub checks: Vec<(String, String)>,
    pub value: PackedValue,
}

const MANIFEST_CHECKS: [(&str, &str); 10] = [
    ("artifact-backed", PLUGIN_DECISION_PASS),
    ("host-abi-version", PLUGIN_DECISION_PASS),
    ("declared-lifecycle", PLUGIN_DECISION_PASS),
    ("declared-effects", PLUGIN_DECISION_PASS),
    ("declared-hostcalls", PLUGIN_DECISION_PASS),
    ("extension-contracts-bound", PLUGIN_DECISION_PASS),
    ("explicit-policy", PLUGIN_DECISION_PASS),
    ("explicit-resource", PLUGIN_DECISION_PASS),
    ("supply-chain-bound", PLUGIN_DECISION_PASS),
    ("no-ambient-authority", PLUGIN_DECISION_PASS),
];

/// The id, artifact, ABI, and lifecycle rules, and the non-empty declared ref lists.
fn admit(input: &PluginManifestInput<'_>) -> Result<()> {
    rule::plugin_id(input.plugin_id)?;
    rule::reference(input.artifact_ref, molten_preserves_core::view::FieldLabel("plugin artifact ref"))?;
    rule::abi(input.abi)?;
    rule::lifecycle_callbacks(input.lifecycle_callbacks)?;
    rule::non_empty_references(input.effect_manifest_refs, "plugin effect manifest refs")?;
    rule::non_empty_references(input.hostcall_refs, "plugin hostcall refs")?;
    rule::non_empty_references(input.schema_refs, "plugin schema refs")?;
    rule::non_empty_references(input.policy_refs, "plugin policy refs")?;
    rule::non_empty_references(input.resource_refs, "plugin resource refs")?;
    rule::non_empty_references(input.supply_chain_refs, "plugin supply-chain refs")?;
    rule::references(input.extension_contract_refs, "plugin extension contract refs")
}

/// The canonical `plugin-manifest-v1` record of an admitted manifest.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_manifest_value(input: &PluginManifestInput<'_>) -> Result<PackedValue> {
    admit(input)?;
    Ok(record("plugin-manifest-v1", vec![
        string(PLUGIN_MANIFEST_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("plugin-id"), input.plugin_id),
        tagged_text(molten_preserves_core::view::FieldLabel("artifact"), input.artifact_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("abi"), input.abi),
        tagged("lifecycle", texts(input.lifecycle_callbacks)),
        tagged("effects", refs_sequence(input.effect_manifest_refs)),
        tagged("hostcalls", refs_sequence(input.hostcall_refs)),
        tagged("schemas", refs_sequence(input.schema_refs)),
        tagged("policy", refs_sequence(input.policy_refs)),
        tagged("resource", refs_sequence(input.resource_refs)),
        tagged("supply-chain", refs_sequence(input.supply_chain_refs)),
        tagged("extension-contracts", refs_sequence(input.extension_contract_refs)),
        checks_value(&MANIFEST_CHECKS),
    ]))
}

/// Reads and admits a manifest of either arity: the contract-refs field is optional.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_manifest(value: &PackedValue) -> Result<PluginManifest> {
    let fields = pick::record_any(value, "plugin-manifest-v1")?;
    let field_count = fields.len();
    if field_count != PLUGIN_MANIFEST_BASE_ARITY && field_count != PLUGIN_MANIFEST_CONTRACTS_ARITY {
        return Err(KernelError::invalid_harness(format!(
            "expected <plugin-manifest-v1 ...> with arity {PLUGIN_MANIFEST_BASE_ARITY} or \
             {PLUGIN_MANIFEST_CONTRACTS_ARITY}, got {field_count}"
        )));
    }
    let context = molten_preserves_core::view::FieldLabel("plugin manifest");
    pick::schema(&fields[0], PLUGIN_MANIFEST_SCHEMA, context)?;
    let declared = Declared::read(fields)?;
    let checks = pick::checks(&fields[field_count.saturating_sub(1)])?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "artifact-backed",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "no-ambient-authority",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    admit(&declared.input())?;
    debug_assert!(!declared.plugin_id.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(declared.into_manifest(value, checks))
}

/// The declared fields of a manifest record, before admission.
struct Declared {
    plugin_id: String,
    artifact_ref: String,
    abi: String,
    lifecycle_callbacks: Vec<String>,
    effect_manifest_refs: Vec<String>,
    hostcall_refs: Vec<String>,
    schema_refs: Vec<String>,
    policy_refs: Vec<String>,
    resource_refs: Vec<String>,
    supply_chain_refs: Vec<String>,
    extension_contract_refs: Vec<String>,
}

impl Declared {
    /// Reads the declared fields in record order.
    fn read(fields: &[PackedValue]) -> Result<Self> {
        Ok(Self {
            plugin_id: pick::tagged_text(&fields[1], "plugin-id")?,
            artifact_ref: pick::tagged_ref(&fields[2], "artifact")?,
            abi: pick::tagged_text(&fields[3], "abi")?,
            lifecycle_callbacks: pick::tagged_texts(&fields[4], "lifecycle")?,
            effect_manifest_refs: pick::tagged_refs(&fields[5], "effects")?,
            hostcall_refs: pick::tagged_refs(&fields[6], "hostcalls")?,
            schema_refs: pick::tagged_refs(&fields[7], "schemas")?,
            policy_refs: pick::tagged_refs(&fields[8], "policy")?,
            resource_refs: pick::tagged_refs(&fields[9], "resource")?,
            supply_chain_refs: pick::tagged_refs(&fields[10], "supply-chain")?,
            extension_contract_refs: if fields.len() == PLUGIN_MANIFEST_CONTRACTS_ARITY {
                pick::tagged_refs(&fields[11], "extension-contracts")?
            } else {
                Vec::new()
            },
        })
    }

    fn input(&self) -> PluginManifestInput<'_> {
        PluginManifestInput {
            plugin_id: &self.plugin_id,
            artifact_ref: &self.artifact_ref,
            abi: &self.abi,
            lifecycle_callbacks: &self.lifecycle_callbacks,
            effect_manifest_refs: &self.effect_manifest_refs,
            hostcall_refs: &self.hostcall_refs,
            schema_refs: &self.schema_refs,
            policy_refs: &self.policy_refs,
            resource_refs: &self.resource_refs,
            supply_chain_refs: &self.supply_chain_refs,
            extension_contract_refs: &self.extension_contract_refs,
        }
    }

    fn into_manifest(self, value: &PackedValue, checks: Vec<(String, String)>) -> PluginManifest {
        PluginManifest {
            manifest_ref: canonical_hash(value),
            plugin_ref: plugin_identity_ref(PluginIdentity {
                plugin_id: &self.plugin_id,
                artifact_ref: &self.artifact_ref,
            }),
            plugin_id: self.plugin_id,
            artifact_ref: self.artifact_ref,
            abi: self.abi,
            lifecycle_callbacks: self.lifecycle_callbacks,
            effect_manifest_refs: self.effect_manifest_refs,
            hostcall_refs: self.hostcall_refs,
            schema_refs: self.schema_refs,
            policy_refs: self.policy_refs,
            resource_refs: self.resource_refs,
            supply_chain_refs: self.supply_chain_refs,
            extension_contract_refs: self.extension_contract_refs,
            checks,
            value: value.clone(),
        }
    }
}

struct PluginIdentity<'a> {
    plugin_id: &'a str,
    artifact_ref: &'a str,
}

/// The identity of a plugin id bound to its artifact.
fn plugin_identity_ref(identity: PluginIdentity<'_>) -> String {
    canonical_hash(&record("plugin-identity-v1", vec![string(identity.plugin_id), string(identity.artifact_ref)]))
}

/// The ref a manifest declares for the primitive hostcall `operation`.
pub(crate) fn primitive_hostcall_ref(operation: &str) -> String {
    canonical_hash(&record("plugin-hostcall", vec![string(operation)]))
}

pub fn storage_read_hostcall_ref() -> String {
    primitive_hostcall_ref("storage.read")
}

pub fn network_open_hostcall_ref() -> String {
    primitive_hostcall_ref("network.open")
}
