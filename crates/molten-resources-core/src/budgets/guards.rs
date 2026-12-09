//! Runtime limit diagnostics: hard caps, unit coherence, and override widening.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const LIMIT_DIAGNOSTIC_LIMIT: u64 = 64;

pub(super) fn collect_limit_diagnostics(
    input: RuntimeLimitAdmissionInput<'_>,
    limits: EffectiveRuntimeLimits,
    diagnostics: &mut impl VecSink<String>,
) -> Result<()> {
    let caps = input.hard_caps;
    for (selected, cap, label) in [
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
    ] {
        if selected > cap {
            push_limit_diagnostic(diagnostics, format!("{label} selected {selected} exceeds hard cap {cap}"))?;
        }
    }
    check_limit_coherence(limits, diagnostics)?;
    check_override_widening(input, limits, diagnostics)
}

fn check_limit_coherence(limits: EffectiveRuntimeLimits, diagnostics: &mut impl VecSink<String>) -> Result<()> {
    for (is_incoherent, diagnostic) in [
        (
            limits.live_join_timeout_ms > limits.live_listener_timeout_ms,
            "live join timeout exceeds listener timeout envelope",
        ),
        (limits.frame_bytes > limits.session_bytes, "frame bytes exceed session byte budget"),
        (limits.live_send_attempts > limits.queue_depth, "live attempts exceed queue depth budget"),
        (limits.retention_scan_items < limits.queue_depth, "retention scan bound is smaller than queue depth"),
    ] {
        if is_incoherent {
            push_limit_diagnostic(diagnostics, diagnostic.to_string())?;
        }
    }
    Ok(())
}

fn check_override_widening(
    input: RuntimeLimitAdmissionInput<'_>,
    limits: EffectiveRuntimeLimits,
    diagnostics: &mut impl VecSink<String>,
) -> Result<()> {
    if input.allow_widening_overrides {
        return Ok(());
    }
    let profile = input.profile;
    for (selected, profile_value, label) in [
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
    ] {
        if selected > profile_value {
            push_limit_diagnostic(diagnostics, format!("{label} widens selected profile value"))?;
        }
    }
    Ok(())
}

fn push_limit_diagnostic(diagnostics: &mut impl VecSink<String>, diagnostic: String) -> Result<()> {
    molten_preserves_core::bounded::push(diagnostics, diagnostic, LIMIT_DIAGNOSTIC_LIMIT, "runtime limit diagnostics")?;
    Ok(())
}
