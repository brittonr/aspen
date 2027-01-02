//! Profile diagnostics and the override policy: which overrides a tier accepts, and the effective
//! profile they produce.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Diagnostics on the checked profile itself: runtime Nickel evaluation, a tampered profile ref and
/// unsupported or missing adapters.
pub(super) fn collect_checked_diagnostics(profile: &Checked) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if profile.source_kind == SOURCE_KIND_NICKEL_SOURCE {
        diagnostics.push("runtime-nickel-evaluation-denied:startup-consumes-checked-exports".to_string());
    }
    if let Some(actual) = profile.actual_profile_ref.as_ref()
        && actual != &profile.profile_ref
    {
        diagnostics.push(format!("profile-ref-mismatch:expected={}:actual={actual}", profile.profile_ref));
    }
    diagnostics.extend(collect_adapter_diagnostics(&profile.adapters));
    diagnostics
}

fn collect_adapter_diagnostics(adapters: &[AdapterBinding]) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(adapters.len().saturating_add(REQUIRED_RUNTIME_ADAPTERS.len()));
    for adapter in adapters {
        if !REQUIRED_RUNTIME_ADAPTERS.contains(&adapter.name.as_str()) {
            diagnostics.push(format!("unsupported-node-adapter-profile:{}", adapter.name));
        }
    }
    for required in REQUIRED_RUNTIME_ADAPTERS {
        if !adapters.iter().any(|adapter| adapter.name == *required) {
            diagnostics.push(format!("missing-required-node-adapter:{required}"));
        }
    }
    diagnostics
}

/// Records each accepted override and denies the rest; returns `(accepted, diagnostics)`.
pub(super) fn collect_override_diagnostics(profile: &Checked, overrides: &Overrides) -> (Vec<String>, Vec<String>) {
    let mut accepted = Vec::new();
    let mut diagnostics = Vec::new();
    if let Some(state_root_ref) = overrides.state_root_ref.as_ref() {
        match decide_override(profile, (OVERRIDE_STATE_ROOT_REF, state_root_ref)) {
            Ok(note) => accepted.push(note),
            Err(note) => diagnostics.push(note),
        }
    }
    if let Some(adapters) = overrides.adapters.as_ref() {
        let value = adapter_override_text(adapters);
        match decide_override(profile, (OVERRIDE_ADAPTER_REFS, &value)) {
            Ok(note) => accepted.push(note),
            Err(note) => diagnostics.push(note),
        }
        if profile.tier == TIER_RELEASE {
            diagnostics.extend(collect_adapter_diagnostics(adapters));
        }
    }
    if let Some(policy_refs) = overrides.policy_refs.as_ref() {
        let value = policy_refs.join(",");
        match decide_override(profile, (OVERRIDE_POLICY_REFS, &value)) {
            Ok(note) => accepted.push(note),
            Err(note) => diagnostics.push(note),
        }
        if profile.tier == TIER_RELEASE && policy_refs.is_empty() {
            diagnostics.push("denied-release-invariant-override:policy-refs-empty".to_string());
        }
    }
    debug_assert!(profile.tier != TIER_RELEASE || accepted.is_empty());
    debug_assert!(accepted.len() <= 3);
    (accepted, diagnostics)
}

/// Accepts the `(field, value)` override when the profile allows it, and denies it otherwise.
fn decide_override(profile: &Checked, (field, value): (&str, &str)) -> core::result::Result<String, String> {
    if allows_override(profile, field) {
        Ok(format!("accepted-override:{field}={value}"))
    } else {
        Err(format!("denied-profile-override:{field}"))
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
