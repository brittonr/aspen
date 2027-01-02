//! Node profile config resolution: a checked profile export plus overrides, or the local fixture
//! defaults, resolved into the canonical node config and its `<node-profile-config-resolution-v1
//! ...>` receipt.
//!
//! The receipt is startup evidence only; it grants no authority, source-gate acceptance or release
//! eligibility.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod checks;
mod overrides;
mod receipt;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use self::checks::*;
use self::overrides::*;
use self::receipt::*;
use crate::bindings::*;
use crate::denial::*;

type AdapterBinding = NodeAdapterBinding;

const PROFILE_RESOLUTION_SCHEMA: &str = "molten.node.profile-config-resolution.v1";
const DECISION_PASS: &str = "pass";
const DECISION_DENY: &str = "deny";
const TIER_DEVELOPMENT: &str = "development";
const TIER_PILOT: &str = "pilot";
const TIER_RELEASE: &str = "release";
const SOURCE_KIND_CHECKED_EXPORT: &str = "checked-export";
const SOURCE_KIND_PROFILE_REF: &str = "profile-ref";
const SOURCE_KIND_NICKEL_SOURCE: &str = "nickel-source";
const LOCAL_FIXTURE_CAVEAT: &str = "local-fixture-config";
const EVIDENCE_ONLY_CAVEAT: &str = "profile-backed node config is startup evidence only and does not grant authority, source-gate acceptance, adapter readiness, resource sufficiency, retention clearance, transport correctness, deployment trust, or release eligibility";
const OVERRIDE_STATE_ROOT_REF: &str = "state-root-ref";
const OVERRIDE_POLICY_REFS: &str = "policy-refs";
const OVERRIDE_ADAPTER_REFS: &str = "adapter-profile-refs";
const MAX_DIAGNOSTICS: usize = 256;
const MAX_REFS: usize = 128;
const MAX_ADAPTERS: usize = 16;
const MAX_OVERRIDES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub profile_ref: String,
    pub actual_profile_ref: Option<String>,
    pub source_kind: String,
    pub tier: String,
    pub schema_id: String,
    pub schema_version: String,
    pub source_language: String,
    pub profile_identity: String,
    pub state_root_ref: String,
    pub adapters: Vec<AdapterBinding>,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_profile_refs: Vec<String>,
    pub overrideable_fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Overrides {
    pub state_root_ref: Option<String>,
    pub adapters: Option<Vec<AdapterBinding>>,
    pub policy_refs: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackedInput {
    pub identity_ref: String,
    pub profile: Checked,
    pub overrides: Overrides,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalDefaultInput {
    pub identity_ref: String,
    pub state_root_ref: String,
    pub adapters: Vec<AdapterBinding>,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_profile_refs: Vec<String>,
}

/// A resolution decision with its node config and receipt, in the caller's value representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved<V = PackedValue> {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub accepted_overrides: Vec<String>,
    pub profile_metadata_refs: Vec<String>,
    pub config_ref: String,
    pub config_value: V,
    pub resolution_ref: String,
    pub resolution_value: V,
}

impl<V> Resolved<V> {
    /// The same resolution with its config and receipt values converted by `convert`.
    pub fn try_map_values<W, E>(self, mut convert: impl FnMut(V) -> Result<W, E>) -> Result<Resolved<W>, E> {
        Ok(Resolved {
            decision: self.decision,
            diagnostics: self.diagnostics,
            accepted_overrides: self.accepted_overrides,
            profile_metadata_refs: self.profile_metadata_refs,
            config_ref: self.config_ref,
            config_value: convert(self.config_value)?,
            resolution_ref: self.resolution_ref,
            resolution_value: convert(self.resolution_value)?,
        })
    }
}

/// Resolves a checked profile export and its overrides into the effective node config.
// r[impl molten.node_runtime.profile_backed_config]
// r[impl molten.node_runtime.profile_override_policy]
// r[impl molten.node_runtime.profile_startup_receipt_binding]
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn resolve_backed(input: &BackedInput) -> Result<Resolved> {
    validate_ref(&input.identity_ref, molten_preserves_core::view::FieldLabel("node profile identity ref"))?;
    validate_checked(&input.profile)?;
    validate_overrides(&input.overrides)?;
    let mut diagnostics = collect_checked_diagnostics(&input.profile);
    let (accepted_overrides, override_diagnostics) = collect_override_diagnostics(&input.profile, &input.overrides);
    diagnostics.extend(override_diagnostics);
    let effective = effective(&input.profile, &input.overrides);
    let config_value = node_config_value(&ConfigValueInput {
        identity_ref: &input.identity_ref,
        state_root_ref: &effective.state_root_ref,
        adapters: &effective.adapters,
        policy_refs: &effective.policy_refs,
        capability_refs: &effective.capability_refs,
        resource_refs: &effective.resource_refs,
        effect_profile_refs: &effective.effect_profile_refs,
    })?;
    let profile = &input.profile;
    debug_assert!(!profile.profile_ref.is_empty());
    debug_assert!(!effective.adapters.is_empty());
    finish_resolution(FinishResolutionInput {
        identity_ref: &input.identity_ref,
        profile_ref: &profile.profile_ref,
        tier: &profile.tier,
        schema_id: &profile.schema_id,
        schema_version: &profile.schema_version,
        source_language: &profile.source_language,
        profile_identity: &profile.profile_identity,
        accepted_overrides,
        diagnostics,
        config_value,
        caveats: Vec::new(),
    })
}

/// Resolves the local fixture defaults, caveated so they never stand in for release evidence.
// r[impl molten.node_runtime.local_default_config_caveat]
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn resolve_local_default(input: &LocalDefaultInput) -> Result<Resolved> {
    validate_local_default(input)?;
    let config_value = node_config_value(&ConfigValueInput {
        identity_ref: &input.identity_ref,
        state_root_ref: &input.state_root_ref,
        adapters: &input.adapters,
        policy_refs: &input.policy_refs,
        capability_refs: &input.capability_refs,
        resource_refs: &input.resource_refs,
        effect_profile_refs: &input.effect_profile_refs,
    })?;
    let local_fixture_profile_ref = content_ref_from_bytes(LOCAL_FIXTURE_CAVEAT.as_bytes());
    debug_assert!(!local_fixture_profile_ref.is_empty());
    debug_assert!(!input.adapters.is_empty());
    finish_resolution(FinishResolutionInput {
        identity_ref: &input.identity_ref,
        profile_ref: &local_fixture_profile_ref,
        tier: TIER_DEVELOPMENT,
        schema_id: molten_preserves_core::schema::NODE_CONFIG_SCHEMA,
        schema_version: "1",
        source_language: "rust-local-defaults",
        profile_identity: LOCAL_FIXTURE_CAVEAT,
        accepted_overrides: Vec::new(),
        diagnostics: vec![LOCAL_FIXTURE_CAVEAT.to_string()],
        config_value,
        caveats: vec![LOCAL_FIXTURE_CAVEAT.to_string()],
    })
}

#[cfg(test)]
mod tests;
