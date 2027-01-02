//! Runtime limit admission: profile and hard-cap validation, override selection, and the
//! receipted decision.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Admit a runtime limit profile with its overrides against compiled hard caps. The decision
/// denies, with every diagnostic, when a selected limit breaks a hard cap, a unit coherence rule,
/// or (unless widening is allowed) widens the profile.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn admit_runtime_limits(input: RuntimeLimitAdmissionInput<'_>) -> Result<RuntimeLimitAdmission> {
    validate_runtime_profile(input.profile)?;
    validate_hard_caps(*input.hard_caps)?;
    let limits = apply_limit_overrides(input)?;
    let diagnostics = collect_limit_diagnostics(input, limits)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" }.to_string();
    let profile_ref = canonical_hash(&runtime_limit_profile_value(input.profile));
    let value = runtime_limit_admission_value(LimitAdmissionValueInput {
        decision: &decision,
        profile_ref: &profile_ref,
        limits,
        diagnostics: &diagnostics,
    });
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!profile_ref.is_empty());
    Ok(RuntimeLimitAdmission {
        decision,
        profile_ref,
        limits,
        diagnostics,
        value,
    })
}

fn apply_limit_overrides(input: RuntimeLimitAdmissionInput<'_>) -> Result<EffectiveRuntimeLimits> {
    let profile = input.profile;
    let overrides = input.overrides;
    let limits = EffectiveRuntimeLimits {
        service_tick_ms: select_limit(profile.service_tick_ms, overrides.service_tick_ms, "service tick")?,
        queue_depth: select_limit(profile.queue_depth, overrides.queue_depth, "queue depth")?,
        live_send_attempts: select_limit(profile.live_send_attempts, overrides.live_send_attempts, "live attempts")?,
        live_join_timeout_ms: select_limit(
            profile.live_join_timeout_ms,
            overrides.live_join_timeout_ms,
            "live join timeout",
        )?,
        live_listener_timeout_ms: select_limit(
            profile.live_listener_timeout_ms,
            overrides.live_listener_timeout_ms,
            "live listener timeout",
        )?,
        frame_bytes: select_limit(profile.frame_bytes, overrides.frame_bytes, "frame bytes")?,
        session_bytes: select_limit(profile.session_bytes, overrides.session_bytes, "session bytes")?,
        chunk_bytes: select_limit(profile.chunk_bytes, overrides.chunk_bytes, "chunk bytes")?,
        retention_scan_items: select_limit(
            profile.retention_scan_items,
            overrides.retention_scan_items,
            "retention scan",
        )?,
        harness_steps: select_limit(profile.harness_steps, overrides.harness_steps, "harness steps")?,
        used_default_budget: profile.profile_source_ref.is_none(),
    };
    debug_assert!(limits.service_tick_ms > 0 && limits.queue_depth > 0);
    debug_assert_eq!(limits.used_default_budget, profile.profile_source_ref.is_none());
    Ok(limits)
}

fn validate_runtime_profile(profile: &RuntimeLimitProfile) -> Result<()> {
    validate_limit_token(&profile.profile_name, FieldLabel("runtime limit profile name"))?;
    validate_limit_token(&profile.profile_tier, FieldLabel("runtime limit profile tier"))?;
    match profile.profile_source_ref.as_deref() {
        Some(source_ref) => require_bare_ref(source_ref),
        None => Ok(()),
    }
}

fn validate_hard_caps(caps: RuntimeLimitHardCaps) -> Result<()> {
    select_limit(caps.control_tick_ms, None, "control tick hard cap")?;
    select_limit(caps.live_send_attempts, None, "live attempts hard cap")?;
    select_limit(caps.live_join_timeout_ms, None, "join timeout hard cap")?;
    select_limit(caps.live_listener_timeout_ms, None, "listener timeout hard cap")?;
    select_limit(caps.frame_bytes, None, "frame byte hard cap")?;
    select_limit(caps.session_bytes, None, "session byte hard cap")?;
    select_limit(caps.chunk_bytes, None, "chunk byte hard cap")?;
    select_limit(caps.retention_scan_items, None, "retention scan hard cap")?;
    select_limit(caps.harness_steps, None, "harness step hard cap")?;
    select_limit(caps.queue_depth, None, "queue depth hard cap")?;
    Ok(())
}

/// The override when present, else the profile value; zero is refused.
fn select_limit(profile_value: u64, override_value: Option<u64>, label: &'static str) -> Result<u64> {
    let selected = override_value.unwrap_or(profile_value);
    if selected == 0 {
        return Err(ResourceError::Count(CountError::NonPositiveLimit { label }));
    }
    Ok(selected)
}

fn validate_limit_token(value: &str, field: FieldLabel) -> Result<()> {
    if value.is_empty() {
        return Err(ResourceError::Field(FieldError::EmptyToken { field: field.0 }));
    }
    let is_token = value.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_');
    if is_token {
        return Ok(());
    }
    Err(ResourceError::Field(FieldError::InvalidToken { field: field.0 }))
}
