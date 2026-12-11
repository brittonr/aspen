//! Profile diagnostics and the override policy: which overrides a tier accepts, and the effective
//! profile they produce.

use molten_preserves_core::bounded::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Diagnostics on the checked profile itself: runtime Nickel evaluation, a tampered profile ref and
/// unsupported or missing adapters.
pub(super) fn collect_checked_diagnostics(profile: &Checked, diagnostics: &mut impl VecSink<String>) {
    if profile.source_kind == SOURCE_KIND_NICKEL_SOURCE {
        diagnostics.push_item("runtime-nickel-evaluation-denied:startup-consumes-checked-exports".to_string());
    }
    if let Some(actual) = profile.actual_profile_ref.as_ref()
        && actual != &profile.profile_ref
    {
        diagnostics.push_item(format!("profile-ref-mismatch:expected={}:actual={actual}", profile.profile_ref));
    }
    collect_adapter_diagnostics(&profile.adapters, diagnostics);
}

fn collect_adapter_diagnostics(adapters: &[AdapterBinding], diagnostics: &mut impl VecSink<String>) {
    for adapter in adapters {
        if !REQUIRED_RUNTIME_ADAPTERS.contains(&adapter.name.as_str()) {
            diagnostics.push_item(format!("unsupported-node-adapter-profile:{}", adapter.name));
        }
    }
    for required in REQUIRED_RUNTIME_ADAPTERS {
        if !adapters.iter().any(|adapter| adapter.name == *required) {
            diagnostics.push_item(format!("missing-required-node-adapter:{required}"));
        }
    }
}

/// Records each accepted override and denies the rest; returns the accepted overrides.
pub(super) fn collect_override_diagnostics(
    profile: &Checked,
    overrides: &Overrides,
    diagnostics: &mut impl VecSink<String>,
) -> Vec<String> {
    let mut accepted = Vec::new();
    if let Some(state_root_ref) = overrides.state_root_ref.as_ref() {
        decide_override(profile, (OVERRIDE_STATE_ROOT_REF, state_root_ref), diagnostics, &mut accepted);
    }
    if let Some(adapters) = overrides.adapters.as_ref() {
        let value = adapter_override_text(adapters);
        decide_override(profile, (OVERRIDE_ADAPTER_REFS, &value), diagnostics, &mut accepted);
        if profile.tier == TIER_RELEASE {
            collect_adapter_diagnostics(adapters, diagnostics);
        }
    }
    if let Some(policy_refs) = overrides.policy_refs.as_ref() {
        let value = policy_refs.join(",");
        decide_override(profile, (OVERRIDE_POLICY_REFS, &value), diagnostics, &mut accepted);
        if profile.tier == TIER_RELEASE && policy_refs.is_empty() {
            diagnostics.push_item("denied-release-invariant-override:policy-refs-empty".to_string());
        }
    }
    accepted
}

/// Accepts the `(field, value)` override when the profile allows it, and denies it otherwise.
fn decide_override(
    profile: &Checked,
    (field, value): (&str, &str),
    diagnostics: &mut impl VecSink<String>,
    accepted: &mut impl VecSink<String>,
) {
    if allows_override(profile, field) {
        accepted.push_item(format!("accepted-override:{field}={value}"));
    } else {
        diagnostics.push_item(format!("denied-profile-override:{field}"));
    }
}

fn adapter_override_text(adapters: &[AdapterBinding]) -> String {
    let bindings: Vec<String> =
        adapters.iter().map(|adapter| format!("{}={}", adapter.name, adapter.profile_ref)).collect();
    bindings.join(",")
}

/// Whether the profile lists `field` as overrideable and its tier is not `release`.
fn allows_override(profile: &Checked, field: &str) -> bool {
    lists_overrideable(profile, field) && profile.tier != TIER_RELEASE
}

fn lists_overrideable(profile: &Checked, field: &str) -> bool {
    profile.overrideable_fields.iter().any(|allowed| allowed == field)
}

/// The profile with every accepted override applied.
pub(super) fn effective(profile: &Checked, overrides: &Overrides) -> Checked {
    let mut effective = profile.clone();
    if let Some(state_root_ref) = overrides.state_root_ref.as_ref()
        && allows_override(profile, OVERRIDE_STATE_ROOT_REF)
    {
        effective.state_root_ref.clone_from(state_root_ref);
    }
    if let Some(adapters) = overrides.adapters.as_ref()
        && allows_override(profile, OVERRIDE_ADAPTER_REFS)
    {
        effective.adapters.clone_from(adapters);
    }
    if let Some(policy_refs) = overrides.policy_refs.as_ref()
        && allows_override(profile, OVERRIDE_POLICY_REFS)
    {
        effective.policy_refs.clone_from(policy_refs);
    }
    effective
}
