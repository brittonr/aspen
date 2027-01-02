//! Bounded Hegel properties: whatever the telemetry, routing never attempts the fast path when the
//! profile is disabled or original-only or a path is unavailable, nor without health telemetry.

const MAX_SAMPLES: u32 = 48;
const MAX_TICK_STEP: u64 = 40;
const MAX_LATENCY: u64 = 60;
const PERMILLE_LIMIT: u32 = 1_200;
const INFLIGHT_LIMIT: u32 = 8;
const OBSERVATION_KINDS: u32 = 4;

type Outcome = super::Outcome;
type Purpose = super::Purpose;

fn draw_u64(tc: &hegel::TestCase, max: u64) -> u64 {
    tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(max))
}

fn draw_u32(tc: &hegel::TestCase, max: u32) -> u32 {
    tc.draw(hegel::generators::integers::<u32>().min_value(0).max_value(max))
}

fn draw_fast(tc: &hegel::TestCase) -> super::Observation {
    let outcome = match draw_u32(tc, 2) {
        0 => Outcome::Committed,
        1 => Outcome::Conflict,
        _ => Outcome::Fallback,
    };
    let purpose = if tc.draw(hegel::generators::booleans()) {
        Purpose::Probe
    } else {
        Purpose::Routed
    };
    super::fast(draw_u64(tc, MAX_LATENCY), outcome, purpose)
}

fn draw_observation(tc: &hegel::TestCase, with_health: bool) -> super::Observation {
    match draw_u32(tc, OBSERVATION_KINDS - 1) {
        0 if with_health => super::health(tc.draw(hegel::generators::booleans())),
        1 => super::resource(super::ResourceLoad {
            inflight_fast_attempts: draw_u32(tc, INFLIGHT_LIMIT),
            fast_resource_permille: draw_u32(tc, PERMILLE_LIMIT),
        }),
        2 => super::base(draw_u64(tc, MAX_LATENCY)),
        _ => draw_fast(tc),
    }
}

/// An arbitrary window: up to `MAX_SAMPLES` observations at arbitrary non-decreasing ticks.
fn draw_window(tc: &hegel::TestCase, with_health: bool) -> super::Window {
    let mut window = super::empty_window();
    let mut tick = super::NOW - super::SPAN;
    for _ in 0..draw_u32(tc, MAX_SAMPLES) {
        tick += draw_u64(tc, MAX_TICK_STEP);
        super::record(&mut window, tick, draw_observation(tc, with_health));
    }
    window.advance(tick + draw_u64(tc, MAX_TICK_STEP)).expect("monotonic tick");
    window
}

fn draw_policy(tc: &hegel::TestCase) -> super::Adaptive {
    let mut policy = super::adaptive();
    policy.health.max_unhealthy_samples = draw_u32(tc, 2);
    policy.conflict.max_conflict_permille = draw_u32(tc, 1_000);
    policy.windows.latency.min_samples = draw_u32(tc, 3) + 1;
    if tc.draw(hegel::generators::booleans()) {
        policy.on_missing_telemetry = super::MissingPolicy::Deny;
    }
    policy
}

/// One of the four blockers: a disabled profile, an original-only profile, a lost fast path, or a
/// lost base path. Each alone forbids a fast attempt whatever the telemetry says.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[hegel::test(test_cases = 128)]
fn hegel_disabled_or_unavailable_never_routes_fast(tc: hegel::TestCase) {
    let mut profile = super::profile_with(draw_policy(&tc));
    let mut availability = super::available();
    match draw_u32(&tc, 3) {
        0 => profile.enablement = super::Enablement::Disabled,
        1 => profile.policy = super::Policy::OriginalOnly,
        2 => availability.fast_available = false,
        _ => availability.base_available = false,
    }
    availability.base_available &= tc.draw(hegel::generators::booleans());
    let window = draw_window(&tc, true);
    let decision = crate::acceleration::helm::route(&profile, &window, availability);
    assert!(!decision.attempts_fast_path(), "{decision:?}");
    assert_eq!(decision.choice, super::Choice::OriginalOnly, "{decision:?}");
}

/// No window without health observations is read as a healthy fast path.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[hegel::test(test_cases = 128)]
fn hegel_missing_health_never_routes_fast(tc: hegel::TestCase) {
    let profile = super::profile_with(draw_policy(&tc));
    let window = draw_window(&tc, false);
    let decision = super::decide(&profile, &window);
    assert!(!decision.attempts_fast_path(), "{decision:?}");
}
