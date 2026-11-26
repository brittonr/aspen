//! Runtime limit admission against compiled hard caps, unit coherence, and override widening.

use super::*;

fn admit(profile: &RuntimeLimitProfile, overrides: &RuntimeLimitOverrides) -> RuntimeLimitAdmission {
    admit_runtime_limits(RuntimeLimitAdmissionInput {
        profile,
        hard_caps: &default_runtime_limit_hard_caps(),
        overrides,
        allow_widening_overrides: false,
    })
    .expect("limit admission")
}

#[test]
fn admits_defaults_and_binds_receipt_caveat() {
    let admission = admit(&default_runtime_limit_profile(), &RuntimeLimitOverrides::default());
    assert_eq!(admission.decision, "pass");
    assert!(admission.limits.used_default_budget);
    assert!(contains_string(&admission.value, "present"));
    assert!(contains_string(&admission.value, "pure-limit-admission"));
    assert!(contains_string(&admission.value, &admission.profile_ref));
}

#[test]
fn denies_one_past_hard_cap() {
    let mut profile = default_runtime_limit_profile();
    profile.frame_bytes = default_runtime_limit_hard_caps().frame_bytes + 1;
    let admission = admit(&profile, &RuntimeLimitOverrides::default());
    assert_eq!(admission.decision, "deny");
    assert!(admission.diagnostics.iter().any(|diagnostic| diagnostic.contains("frame bytes")));
    assert!(admission.diagnostics.iter().any(|diagnostic| diagnostic.contains("hard cap")));
}

#[test]
fn denies_incoherent_units() {
    let mut profile = default_runtime_limit_profile();
    profile.live_join_timeout_ms = DEFAULT_LIVE_LISTENER_TIMEOUT_MS + DEFAULT_CONTROL_TICK_MS;
    profile.frame_bytes = DEFAULT_SESSION_BYTES + 1;
    let admission = admit(&profile, &RuntimeLimitOverrides::default());
    assert_eq!(admission.decision, "deny");
    assert!(admission.diagnostics.iter().any(|diagnostic| diagnostic.contains("timeout")));
    assert!(admission.diagnostics.iter().any(|diagnostic| diagnostic.contains("frame bytes")));
}

#[test]
fn denies_widening_overrides_and_accepts_tightening() {
    let profile = default_runtime_limit_profile();
    let widening = RuntimeLimitOverrides {
        queue_depth: Some(profile.queue_depth + 1),
        ..RuntimeLimitOverrides::default()
    };
    let denied = admit(&profile, &widening);
    assert_eq!(denied.decision, "deny");
    assert!(denied.diagnostics.iter().any(|diagnostic| diagnostic.contains("widens")));
    let tightening = RuntimeLimitOverrides {
        queue_depth: Some(profile.queue_depth - 1),
        ..RuntimeLimitOverrides::default()
    };
    let accepted = admit(&profile, &tightening);
    assert_eq!(accepted.decision, "pass");
    assert_eq!(accepted.limits.queue_depth, profile.queue_depth - 1);
}

#[test]
fn malformed_profiles_and_zero_limits_are_refused() {
    let mut profile = default_runtime_limit_profile();
    profile.profile_name = "Local Default".to_string();
    let refused = admit_runtime_limits(RuntimeLimitAdmissionInput {
        profile: &profile,
        hard_caps: &default_runtime_limit_hard_caps(),
        overrides: &RuntimeLimitOverrides::default(),
        allow_widening_overrides: false,
    });
    assert_eq!(refused.expect_err("token").to_string(), "runtime limit profile name must be lowercase ascii token");
    let zero = RuntimeLimitOverrides {
        harness_steps: Some(0),
        ..RuntimeLimitOverrides::default()
    };
    let refused = admit_runtime_limits(RuntimeLimitAdmissionInput {
        profile: &default_runtime_limit_profile(),
        hard_caps: &default_runtime_limit_hard_caps(),
        overrides: &zero,
        allow_widening_overrides: true,
    });
    assert_eq!(refused.expect_err("zero").to_string(), "harness steps must be positive");
}
