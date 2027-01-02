//! Shape checks on profile inputs: canonical refs, known tiers, source kinds and override fields,
//! non-empty metadata and bounded lists. A failed check denies the whole resolution.

use molten_preserves_core::bounded::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn validate_checked(profile: &Checked) -> Result<()> {
    let label = molten_preserves_core::view::FieldLabel;
    validate_ref(&profile.profile_ref, label("checked node profile ref"))?;
    if let Some(actual) = profile.actual_profile_ref.as_ref() {
        validate_ref(actual, label("actual checked node profile ref"))?;
    }
    validate_tier(&profile.tier)?;
    validate_source_kind(&profile.source_kind)?;
    validate_text(label("node profile schema id"), &profile.schema_id)?;
    validate_text(label("node profile schema version"), &profile.schema_version)?;
    validate_text(label("node profile source language"), &profile.source_language)?;
    validate_text(label("node profile identity"), &profile.profile_identity)?;
    validate_ref(&profile.state_root_ref, label("checked node profile state root ref"))?;
    validate_adapters(&profile.adapters)?;
    validate_refs(&profile.policy_refs, "checked node profile policy ref")?;
    validate_refs(&profile.capability_refs, "checked node profile capability ref")?;
    validate_refs(&profile.resource_refs, "checked node profile resource ref")?;
    validate_refs(&profile.effect_profile_refs, "checked node profile effect profile ref")?;
    ensure_count_at_most(profile.overrideable_fields.len(), MAX_OVERRIDES, "node profile overrideable fields")?;
    debug_assert!(profile.overrideable_fields.len() <= MAX_OVERRIDES);
    debug_assert!(!profile.profile_identity.trim().is_empty());
    profile.overrideable_fields.iter().try_for_each(|field| validate_override_field(field))
}

pub(super) fn validate_overrides(overrides: &Overrides) -> Result<()> {
    if let Some(state_root_ref) = overrides.state_root_ref.as_ref() {
        validate_ref(state_root_ref, molten_preserves_core::view::FieldLabel("node profile override state root ref"))?;
    }
    if let Some(adapters) = overrides.adapters.as_ref() {
        validate_adapters(adapters)?;
    }
    if let Some(policy_refs) = overrides.policy_refs.as_ref() {
        validate_refs(policy_refs, "node profile override policy ref")?;
    }
    Ok(())
}

pub(super) fn validate_local_default(input: &LocalDefaultInput) -> Result<()> {
    let label = molten_preserves_core::view::FieldLabel;
    validate_ref(&input.identity_ref, label("local node identity ref"))?;
    validate_ref(&input.state_root_ref, label("local node state root ref"))?;
    validate_adapters(&input.adapters)?;
    validate_refs(&input.policy_refs, "local node policy ref")?;
    validate_refs(&input.capability_refs, "local node capability ref")?;
    validate_refs(&input.resource_refs, "local node resource ref")?;
    validate_refs(&input.effect_profile_refs, "local node effect profile ref")
}

fn validate_tier(tier: &str) -> Result<()> {
    match tier {
        TIER_DEVELOPMENT | TIER_PILOT | TIER_RELEASE => Ok(()),
        other => Err(invalid(format!("unsupported node profile tier {other}"))),
    }
}

fn validate_source_kind(kind: &str) -> Result<()> {
    match kind {
        SOURCE_KIND_CHECKED_EXPORT | SOURCE_KIND_PROFILE_REF | SOURCE_KIND_NICKEL_SOURCE => Ok(()),
        other => Err(invalid(format!("unsupported node profile source kind {other}"))),
    }
}

fn validate_override_field(field: &str) -> Result<()> {
    match field {
        OVERRIDE_STATE_ROOT_REF | OVERRIDE_POLICY_REFS | OVERRIDE_ADAPTER_REFS => Ok(()),
        other => Err(invalid(format!("unsupported node profile override field {other}"))),
    }
}

/// A bounded adapter list whose every binding has a valid name and canonical profile ref.
fn validate_adapters(adapters: &[AdapterBinding]) -> Result<()> {
    ensure_count_at_most(adapters.len(), MAX_ADAPTERS, "node profile adapters")?;
    adapters.iter().try_for_each(|adapter| {
        node_adapter_binding(NodeAdapterBindingInput {
            name: &adapter.name,
            profile_ref: &adapter.profile_ref,
        })
        .map(drop)
    })
}

fn validate_refs(refs: &[String], label: &str) -> Result<()> {
    ensure_count_at_most(refs.len(), MAX_REFS, label)?;
    let field = molten_preserves_core::view::FieldLabel(label);
    refs.iter().try_for_each(|reference| validate_ref(reference, field))
}

pub(super) fn validate_ref(reference: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    validate_content_ref(reference)
        .map_err(|error| invalid(format!("invalid {} {reference}: {}", label.as_str(), error.shell_display())))
}

fn validate_text(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(invalid(format!("{} must not be empty", label.as_str())))
    } else {
        Ok(())
    }
}

fn invalid(message: String) -> KernelError {
    KernelError::NodeProfile(message)
}
