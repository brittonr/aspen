//! Canonical runtime limit profile and admission records.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn runtime_limit_profile_value(profile: &RuntimeLimitProfile) -> PackedValue {
    record("runtime-limit-profile-v1", vec![
        string(RUNTIME_LIMIT_PROFILE_SCHEMA),
        record("name", vec![string(&profile.profile_name)]),
        record("tier", vec![string(&profile.profile_tier)]),
        record("source", vec![optional_ref_value(profile.profile_source_ref.as_deref())]),
        record("service-tick-ms", vec![u64_value(profile.service_tick_ms)]),
        record("queue-depth", vec![u64_value(profile.queue_depth)]),
        record("live-send-attempts", vec![u64_value(profile.live_send_attempts)]),
        record("live-join-timeout-ms", vec![u64_value(profile.live_join_timeout_ms)]),
        record("live-listener-timeout-ms", vec![u64_value(profile.live_listener_timeout_ms)]),
        record("frame-bytes", vec![u64_value(profile.frame_bytes)]),
        record("session-bytes", vec![u64_value(profile.session_bytes)]),
        record("chunk-bytes", vec![u64_value(profile.chunk_bytes)]),
        record("retention-scan-items", vec![u64_value(profile.retention_scan_items)]),
        record("harness-steps", vec![u64_value(profile.harness_steps)]),
        checks_value(&[
            ("compiled-hard-caps-preserved", "pass"),
            ("units-declared", "pass"),
            ("evidence-only-no-authority", "pass"),
        ]),
    ])
}

pub(super) struct LimitAdmissionValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) profile_ref: &'a str,
    pub(super) limits: EffectiveRuntimeLimits,
    pub(super) diagnostics: &'a [String],
}

pub(super) fn runtime_limit_admission_value(input: LimitAdmissionValueInput<'_>) -> PackedValue {
    let LimitAdmissionValueInput {
        decision,
        profile_ref,
        limits,
        diagnostics,
    } = input;
    debug_assert!(!decision.is_empty());
    debug_assert!(!profile_ref.is_empty());
    let caveat = if limits.used_default_budget {
        "present"
    } else {
        "absent"
    };
    record("runtime-limit-admission-v1", vec![
        string(RUNTIME_LIMIT_ADMISSION_SCHEMA),
        record("decision", vec![string(decision)]),
        record("profile-ref", vec![string(profile_ref)]),
        effective_limits_value(limits),
        record("diagnostics", vec![refs_sequence(diagnostics)]),
        record("default-budget-caveat", vec![string(caveat)]),
        checks_value(&[
            ("pure-limit-admission", "pass"),
            ("hard-cap-bounded", "pass"),
            ("effective-limits-receipted", "pass"),
            ("no-authority-grant", "pass"),
        ]),
    ])
}

fn effective_limits_value(limits: EffectiveRuntimeLimits) -> PackedValue {
    record("effective-limits", vec![
        record("service-tick-ms", vec![u64_value(limits.service_tick_ms)]),
        record("queue-depth", vec![u64_value(limits.queue_depth)]),
        record("live-send-attempts", vec![u64_value(limits.live_send_attempts)]),
        record("live-join-timeout-ms", vec![u64_value(limits.live_join_timeout_ms)]),
        record("live-listener-timeout-ms", vec![u64_value(limits.live_listener_timeout_ms)]),
        record("frame-bytes", vec![u64_value(limits.frame_bytes)]),
        record("session-bytes", vec![u64_value(limits.session_bytes)]),
        record("chunk-bytes", vec![u64_value(limits.chunk_bytes)]),
        record("retention-scan-items", vec![u64_value(limits.retention_scan_items)]),
        record("harness-steps", vec![u64_value(limits.harness_steps)]),
    ])
}
