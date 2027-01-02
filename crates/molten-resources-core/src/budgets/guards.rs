//! Runtime limit diagnostics: hard caps, unit coherence, and override widening.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const LIMIT_DIAGNOSTIC_LIMIT: u64 = 64;

pub(super) fn collect_limit_diagnostics(
    input: RuntimeLimitAdmissionInput<'_>,
    limits: EffectiveRuntimeLimits,
) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    for diagnostic in hard_cap_diagnostics(input.hard_caps, limits)
        .into_iter()
        .chain(coherence_diagnostics(limits))
        .chain(override_widening_diagnostics(input, limits))
    {
        molten_preserves_core::bounded::push(
            &mut diagnostics,
            diagnostic,
            LIMIT_DIAGNOSTIC_LIMIT,
            "runtime limit diagnostics",
        )?;
    }
    Ok(diagnostics)
}

fn hard_cap_diagnostics(caps: &RuntimeLimitHardCaps, limits: EffectiveRuntimeLimits) -> Vec<String> {
    [
        (limits.service_tick_ms, caps.control_tick_ms, "service tick ms"),
        (limits.queue_depth, caps.queue_depth, "queue depth"),
        (limits.live_send_attempts, caps.live_send_attempts, "live send attempts"),
        (limits.live_join_timeout_ms, caps.live_join_timeout_ms, "live join timeout ms"),
        (limits.live_listener_timeout_ms, caps.live_listener_timeout_ms, "live listener timeout ms"),
        (limits.frame_bytes, caps.frame_bytes, "frame bytes"),
        (limits.session_bytes, caps.session_bytes, "session bytes"),
        (limits.chunk_bytes, caps.chunk_bytes, "chunk bytes"),
        (limits.retention_scan_items, caps.retention_scan_items, "retention scan items"),
        (limits.harness_steps, caps.harness_steps, "harness steps"),
    ]
    .into_iter()
    .filter(|(selected, cap, _)| selected > cap)
    .map(|(selected, cap, label)| format!("{label} selected {selected} exceeds hard cap {cap}"))
    .collect()
}

fn coherence_diagnostics(limits: EffectiveRuntimeLimits) -> Vec<String> {
    [
        (
            limits.live_join_timeout_ms > limits.live_listener_timeout_ms,
            "live join timeout exceeds listener timeout envelope",
        ),
        (limits.frame_bytes > limits.session_bytes, "frame bytes exceed session byte budget"),
        (limits.live_send_attempts > limits.queue_depth, "live attempts exceed queue depth budget"),
        (limits.retention_scan_items < limits.queue_depth, "retention scan bound is smaller than queue depth"),
    ]
    .into_iter()
    .filter(|(is_incoherent, _)| *is_incoherent)
    .map(|(_, diagnostic)| diagnostic.to_string())
    .collect()
}

fn override_widening_diagnostics(input: RuntimeLimitAdmissionInput<'_>, limits: EffectiveRuntimeLimits) -> Vec<String> {
    if input.allow_widening_overrides {
        return Vec::new();
    }
    let profile = input.profile;
    let diagnostics: Vec<String> = [
        (limits.service_tick_ms, profile.service_tick_ms, "service tick override"),
        (limits.queue_depth, profile.queue_depth, "queue depth override"),
        (limits.live_send_attempts, profile.live_send_attempts, "live attempts override"),
        (limits.live_join_timeout_ms, profile.live_join_timeout_ms, "join timeout override"),
        (limits.live_listener_timeout_ms, profile.live_listener_timeout_ms, "listener timeout override"),
        (limits.frame_bytes, profile.frame_bytes, "frame bytes override"),
        (limits.session_bytes, profile.session_bytes, "session bytes override"),
        (limits.chunk_bytes, profile.chunk_bytes, "chunk bytes override"),
        (limits.retention_scan_items, profile.retention_scan_items, "retention scan override"),
        (limits.harness_steps, profile.harness_steps, "harness steps override"),
    ]
    .into_iter()
    .filter(|(selected, profile_value, _)| selected > profile_value)
    .map(|(_, _, label)| format!("{label} widens selected profile value"))
    .collect();
    debug_assert!(!input.allow_widening_overrides);
    debug_assert!(diagnostics.len() <= 10);
    diagnostics
}
