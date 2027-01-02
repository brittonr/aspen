//! Pure adaptive path selection over a typed routing profile (`course`) and bounded telemetry
//! (`gauge`).
//!
//! [`route`] returns original-only, fast-attempt, or deny with a typed reason. It never picks the
//! fast path for an invalid, disabled, or original-only profile, nor when [`PathAvailability`]
//! reports the fast or base path unavailable. Missing or stale health, resource, or base-latency
//! telemetry follows the profile's explicit [`course::MissingTelemetryPolicy`] and is never read
//! as a healthy fast path. Saturation, conflicts, and exhausted attempt bounds route to the
//! original path without judging the base engine's health; fast-latency evidence is gathered only
//! through bounded, spaced probes. Every threshold is a profile field: the core has no defaults.
//!
//! [`PathAvailability`]: super::compose::PathAvailability

pub mod course;
pub mod gauge;

type Policy = course::AdaptivePolicy;
type Window = gauge::TelemetryWindow;
type Check = fn(&Policy, &Window) -> Option<RouteDecision>;
type Obs = gauge::Observation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteChoice {
    OriginalOnly,
    FastAttempt,
    Deny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemetryKind {
    Health,
    Resource,
    BaseLatency,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteReason {
    InvalidProfile(course::RoutingIssue),
    ProfileDisabled,
    OriginalOnlyPolicy,
    BaseUnavailable,
    FastPathUnavailable,
    TopologyMismatch,
    TelemetryCapacityMismatch,
    MissingTelemetry(TelemetryKind),
    FastPathUnhealthy,
    InflightBound,
    ResourceSaturated,
    ConflictRate,
    BackingOff { until_tick: u64 },
    AttemptBound,
    BaseLatencyBelowThreshold,
    ProbeBound,
    FastSlowerThanBase,
    Probe,
    WithinPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteDecision {
    pub choice: RouteChoice,
    pub reason: RouteReason,
}

impl RouteDecision {
    pub fn attempts_fast_path(&self) -> bool {
        self.choice == RouteChoice::FastAttempt
    }
}

fn decision(choice: RouteChoice, reason: RouteReason) -> RouteDecision {
    RouteDecision { choice, reason }
}

fn original(reason: RouteReason) -> RouteDecision {
    decision(RouteChoice::OriginalOnly, reason)
}

// r[impl molten.consensus.fast_path_acceleration.adaptive_policy]
pub fn route(
    profile: &course::RoutingProfile,
    window: &Window,
    availability: super::compose::PathAvailability,
) -> RouteDecision {
    if let Err(issue) = course::validate(profile) {
        return decision(RouteChoice::Deny, RouteReason::InvalidProfile(issue));
    }
    if profile.enablement == course::RoutingEnablement::Disabled {
        return original(RouteReason::ProfileDisabled);
    }
    let course::RoutingPolicy::Adaptive(adaptive) = &profile.policy else {
        return original(RouteReason::OriginalOnlyPolicy);
    };
    if !availability.base_available {
        return original(RouteReason::BaseUnavailable);
    }
    if !availability.fast_available {
        return original(RouteReason::FastPathUnavailable);
    }
    debug_assert!(availability.base_available);
    debug_assert!(availability.fast_available);
    const CHECKS: [Check; 8] = [
        binding,
        missing_telemetry,
        health,
        resources,
        conflicts,
        backoff,
        attempt_budget,
        base_latency,
    ];
    CHECKS
        .iter()
        .find_map(|check| check(adaptive, window))
        .unwrap_or_else(|| latency_or_probe(adaptive, window))
}

fn at_least(count: usize, minimum: u32) -> bool {
    usize::try_from(minimum).is_ok_and(|minimum| count >= minimum)
}

fn health_of(observation: &gauge::Observation) -> Option<bool> {
    match observation {
        Obs::FastHealth { healthy } => Some(*healthy),
        Obs::Resource { .. } | Obs::BaseLatency { .. } | Obs::FastAttempt { .. } => None,
    }
}

/// `(inflight fast attempts, fast resource use in permille)`.
fn resource_of(observation: &gauge::Observation) -> Option<(u32, u32)> {
    match observation {
        Obs::Resource {
            inflight_fast_attempts,
            fast_resource_permille,
        } => Some((*inflight_fast_attempts, *fast_resource_permille)),
        Obs::FastHealth { .. } | Obs::BaseLatency { .. } | Obs::FastAttempt { .. } => None,
    }
}

fn base_latency_of(observation: &gauge::Observation) -> Option<u64> {
    match observation {
        Obs::BaseLatency { elapsed_ticks } => Some(*elapsed_ticks),
        Obs::FastHealth { .. } | Obs::Resource { .. } | Obs::FastAttempt { .. } => None,
    }
}

fn fast_of(observation: &gauge::Observation) -> Option<(u64, gauge::FastOutcome, gauge::AttemptPurpose)> {
    match observation {
        Obs::FastAttempt {
            elapsed_ticks,
            outcome,
            purpose,
        } => Some((*elapsed_ticks, *outcome, *purpose)),
        Obs::FastHealth { .. } | Obs::Resource { .. } | Obs::BaseLatency { .. } => None,
    }
}

fn mean(values: impl Iterator<Item = u64>) -> Option<u64> {
    let (count, sum) = values.fold((0_u64, 0_u128), |(count, sum), value| {
        (count.saturating_add(1), sum.saturating_add(u128::from(value)))
    });
    u64::try_from(sum.checked_div(u128::from(count))?).ok()
}

/// Telemetry gathered on another topology, or a window not sized by this profile, cannot route.
fn binding(policy: &Policy, window: &Window) -> Option<RouteDecision> {
    if *window.topology() != policy.topology {
        return Some(decision(RouteChoice::Deny, RouteReason::TopologyMismatch));
    }
    let is_sized = policy.telemetry_slots == window.capacity();
    (!is_sized).then(|| decision(RouteChoice::Deny, RouteReason::TelemetryCapacityMismatch))
}

// r[impl molten.consensus.fast_path_acceleration.adaptive_policy]
fn missing_telemetry(policy: &Policy, window: &Window) -> Option<RouteDecision> {
    let windows = &policy.windows;
    let health = window.recent(windows.health.span_ticks).filter_map(health_of).count();
    let resource = window.recent(windows.resource.span_ticks).filter_map(resource_of).count();
    let base = window.recent(windows.latency.span_ticks).filter_map(base_latency_of).count();
    let (kind, _) = [
        (TelemetryKind::Health, at_least(health, windows.health.min_samples)),
        (TelemetryKind::Resource, at_least(resource, windows.resource.min_samples)),
        (TelemetryKind::BaseLatency, at_least(base, windows.latency.min_samples)),
    ]
    .into_iter()
    .find(|(_, is_present)| !is_present)?;
    let choice = match policy.on_missing_telemetry {
        course::MissingTelemetryPolicy::OriginalOnly => RouteChoice::OriginalOnly,
        course::MissingTelemetryPolicy::Deny => RouteChoice::Deny,
    };
    Some(decision(choice, RouteReason::MissingTelemetry(kind)))
}

fn health(policy: &Policy, window: &Window) -> Option<RouteDecision> {
    let span = policy.windows.health.span_ticks;
    let is_latest_unhealthy = window.recent(span).filter_map(health_of).next_back() != Some(true);
    let unhealthy = window.recent(span).filter_map(health_of).filter(|healthy| !healthy).count();
    let is_over_bound = at_least(unhealthy, policy.health.max_unhealthy_samples.saturating_add(1));
    (is_latest_unhealthy || is_over_bound).then(|| original(RouteReason::FastPathUnhealthy))
}

fn resources(policy: &Policy, window: &Window) -> Option<RouteDecision> {
    let span = policy.windows.resource.span_ticks;
    let thresholds = policy.resources;
    let latest_inflight = window.recent(span).filter_map(resource_of).next_back().map(|(inflight, _)| inflight);
    if latest_inflight.is_none_or(|inflight| inflight >= thresholds.max_inflight_fast_attempts) {
        return Some(original(RouteReason::InflightBound));
    }
    let is_saturated = window
        .recent(span)
        .filter_map(resource_of)
        .any(|(_, permille)| permille > thresholds.max_fast_resource_permille);
    is_saturated.then(|| original(RouteReason::ResourceSaturated))
}

fn conflicts(policy: &Policy, window: &Window) -> Option<RouteDecision> {
    let span = policy.windows.conflict.span_ticks;
    let (attempts, conflicted) =
        window
            .recent(span)
            .filter_map(fast_of)
            .fold((0_u64, 0_u64), |(attempts, conflicted), (_, outcome, _)| {
                (
                    attempts.saturating_add(1),
                    conflicted.saturating_add(u64::from(outcome == gauge::FastOutcome::Conflict)),
                )
            });
    let is_observed = attempts >= u64::from(policy.windows.conflict.min_samples);
    let allowed_scaled = u128::from(policy.conflict.max_conflict_permille).saturating_mul(u128::from(attempts));
    let is_over_rate = u128::from(conflicted).saturating_mul(u128::from(course::PERMILLE_SCALE)) > allowed_scaled;
    (is_observed && is_over_rate).then(|| original(RouteReason::ConflictRate))
}

/// Each saturation sample within the lookback multiplies the backoff after the latest one.
fn backoff(policy: &Policy, window: &Window) -> Option<RouteDecision> {
    let rule = policy.backoff;
    let threshold = policy.resources.max_fast_resource_permille;
    let (count, latest) = window
        .recent_samples(rule.lookback_ticks)
        .filter(|sample| resource_of(&sample.observation).is_some_and(|(_, permille)| permille > threshold))
        .fold((0_usize, None), |(count, _), sample| (count.saturating_add(1), Some(sample.tick)));
    let backoff_ticks = (1..count)
        .fold(rule.initial_ticks, |ticks, _| ticks.saturating_mul(u64::from(rule.multiplier)).min(rule.max_ticks));
    let until_tick = latest?.saturating_add(backoff_ticks);
    (window.now() < until_tick).then(|| original(RouteReason::BackingOff { until_tick }))
}

fn attempt_budget(policy: &Policy, window: &Window) -> Option<RouteDecision> {
    let attempts = window.recent(policy.windows.attempts.span_ticks).filter_map(fast_of).count();
    at_least(attempts, policy.attempts.max_fast_attempts).then(|| original(RouteReason::AttemptBound))
}

/// The fast path is attempted only where the declared base latency bound says round trips dominate.
fn base_latency(policy: &Policy, window: &Window) -> Option<RouteDecision> {
    let base = mean(window.recent(policy.windows.latency.span_ticks).filter_map(base_latency_of));
    base.is_none_or(|base| base < policy.latency.min_base_rtt_ticks)
        .then(|| original(RouteReason::BaseLatencyBelowThreshold))
}

fn latency_or_probe(policy: &Policy, window: &Window) -> RouteDecision {
    let span = policy.windows.latency.span_ticks;
    let fast_samples = window.recent(span).filter_map(fast_of).count();
    if !at_least(fast_samples, policy.windows.latency.min_samples) {
        return probe(policy, window);
    }
    let fast_mean = mean(window.recent(span).filter_map(fast_of).map(|(latency, _, _)| latency));
    let base_mean = mean(window.recent(span).filter_map(base_latency_of));
    let (Some(fast_mean), Some(base_mean)) = (fast_mean, base_mean) else {
        return original(RouteReason::MissingTelemetry(TelemetryKind::BaseLatency));
    };
    let allowed = u128::from(base_mean).saturating_mul(u128::from(policy.latency.max_fast_to_base_permille));
    if u128::from(fast_mean).saturating_mul(u128::from(course::PERMILLE_SCALE)) > allowed {
        return original(RouteReason::FastSlowerThanBase);
    }
    decision(RouteChoice::FastAttempt, RouteReason::WithinPolicy)
}

/// Without enough fast-latency samples, only a spaced probe within the probe bound may attempt.
fn probe(policy: &Policy, window: &Window) -> RouteDecision {
    let bounds = policy.attempts;
    let probe_ticks = window
        .recent_samples(policy.windows.attempts.span_ticks)
        .filter(|sample| {
            fast_of(&sample.observation).is_some_and(|(_, _, purpose)| purpose == gauge::AttemptPurpose::Probe)
        })
        .map(|sample| sample.tick);
    let (count, latest) = probe_ticks.fold((0_usize, None), |(count, _), tick| (count.saturating_add(1), Some(tick)));
    let is_spaced = latest.is_none_or(|tick| window.now().saturating_sub(tick) >= bounds.probe_spacing_ticks);
    if at_least(count, bounds.max_probes) || !is_spaced {
        return original(RouteReason::ProbeBound);
    }
    decision(RouteChoice::FastAttempt, RouteReason::Probe)
}
