//! Routing profile, telemetry window, and decision-core tests, with the shared enabled adaptive
//! fixture: every threshold is explicit test data, and `healthy_window` satisfies each one.

mod gates;
mod properties;
mod ring;
mod validation;
mod verdicts;

type Profile = crate::acceleration::helm::course::RoutingProfile;
type Adaptive = crate::acceleration::helm::course::AdaptivePolicy;
type Policy = crate::acceleration::helm::course::RoutingPolicy;
type Enablement = crate::acceleration::helm::course::RoutingEnablement;
type MissingPolicy = crate::acceleration::helm::course::MissingTelemetryPolicy;
type Issue = crate::acceleration::helm::course::RoutingIssue;
type Window = crate::acceleration::helm::gauge::TelemetryWindow;
type Observation = crate::acceleration::helm::gauge::Observation;
type Outcome = crate::acceleration::helm::gauge::FastOutcome;
type Purpose = crate::acceleration::helm::gauge::AttemptPurpose;
type Decision = crate::acceleration::helm::RouteDecision;
type Reason = crate::acceleration::helm::RouteReason;
type Choice = crate::acceleration::helm::RouteChoice;
type Kind = crate::acceleration::helm::TelemetryKind;

const CAPACITY: u32 = 64;
const SPAN: u64 = 100;
const MIN_SAMPLES: u32 = 2;
const NOW: u64 = 1_000;
const BASE_LATENCY: u64 = 20;
const FAST_LATENCY: u64 = 10;
const MAX_PERMILLE: u32 = 800;
const PROBE_INTERVAL: u64 = 10;
const INITIAL_BACKOFF: u64 = 200;
const MAX_BACKOFF: u64 = 400;
const LOOKBACK: u64 = 1_000;

fn topology() -> crate::acceleration::helm::course::TopologyInputs {
    crate::acceleration::helm::course::TopologyInputs {
        placement_ref: "static-three-replica-placement-v1".to_owned(),
        replica_count: 3,
        locality_ref: "loopback-single-host-v1".to_owned(),
    }
}

fn window_bound() -> crate::acceleration::helm::course::ObservationWindow {
    crate::acceleration::helm::course::ObservationWindow {
        span_ticks: SPAN,
        min_samples: MIN_SAMPLES,
    }
}

fn adaptive() -> Adaptive {
    let bound = window_bound();
    assert_eq!(bound.span_ticks, SPAN);
    assert_eq!(bound.min_samples, MIN_SAMPLES);
    Adaptive {
        telemetry_slots: CAPACITY,
        windows: crate::acceleration::helm::course::ObservationWindows {
            health: bound,
            latency: bound,
            conflict: bound,
            resource: bound,
            attempts: bound,
        },
        attempts: crate::acceleration::helm::course::AttemptBounds {
            max_fast_attempts: 8,
            max_probes: 2,
            probe_spacing_ticks: PROBE_INTERVAL,
        },
        resources: crate::acceleration::helm::course::ResourceThresholds {
            max_inflight_fast_attempts: 4,
            max_fast_resource_permille: MAX_PERMILLE,
        },
        latency: crate::acceleration::helm::course::LatencyThresholds {
            min_base_rtt_ticks: BASE_LATENCY,
            max_fast_to_base_permille: 500,
        },
        conflict: crate::acceleration::helm::course::ConflictThresholds {
            max_conflict_permille: 250,
        },
        health: crate::acceleration::helm::course::HealthRequirements {
            max_unhealthy_samples: 0,
        },
        topology: topology(),
        backoff: crate::acceleration::helm::course::BackoffPolicy {
            lookback_ticks: LOOKBACK,
            initial_ticks: INITIAL_BACKOFF,
            max_ticks: MAX_BACKOFF,
            multiplier: 2,
        },
        on_missing_telemetry: MissingPolicy::OriginalOnly,
    }
}

fn profile_with(adaptive: Adaptive) -> Profile {
    Profile {
        identity: crate::acceleration::helm::course::RoutingIdentity {
            routing_id: "adaptive-test-routing-v1".to_owned(),
            version: 1,
        },
        policy: Policy::Adaptive(alloc::boxed::Box::new(adaptive)),
        ..crate::acceleration::helm::course::original_only_profile()
    }
}

fn profile() -> Profile {
    profile_with(adaptive())
}

/// The enabled adaptive profile with one policy mutation applied.
fn with_policy(mutation: fn(&mut Adaptive)) -> Profile {
    let mut policy = adaptive();
    mutation(&mut policy);
    profile_with(policy)
}

fn empty_window() -> Window {
    Window::new(CAPACITY, topology(), 0).expect("positive capacity")
}

fn record(window: &mut Window, tick: u64, observation: Observation) {
    window.observe(tick, observation).expect("monotonic tick");
}

fn health(healthy: bool) -> Observation {
    Observation::FastHealth { healthy }
}

struct ResourceLoad {
    inflight_fast_attempts: u32,
    fast_resource_permille: u32,
}

fn resource(load: ResourceLoad) -> Observation {
    Observation::Resource {
        inflight_fast_attempts: load.inflight_fast_attempts,
        fast_resource_permille: load.fast_resource_permille,
    }
}

fn base(elapsed_ticks: u64) -> Observation {
    Observation::BaseLatency { elapsed_ticks }
}

fn fast(elapsed_ticks: u64, outcome: Outcome, purpose: Purpose) -> Observation {
    Observation::FastAttempt {
        elapsed_ticks,
        outcome,
        purpose,
    }
}

fn committed() -> Observation {
    fast(FAST_LATENCY, Outcome::Committed, Purpose::Routed)
}

/// Records two fresh health, resource, and base-latency samples at ticks `NOW - 10 ..= NOW - 5`.
fn fill_required(window: &mut Window) {
    let required = [
        health(true),
        resource(ResourceLoad {
            inflight_fast_attempts: 1,
            fast_resource_permille: 100,
        }),
        base(BASE_LATENCY),
    ];
    for (tick, observation) in (NOW - 10..).zip(required.iter().chain(required.iter())) {
        record(window, tick, *observation);
    }
}

/// Every required observation is fresh at `NOW`, but no fast attempt has been observed.
fn required_window() -> Window {
    let mut window = empty_window();
    fill_required(&mut window);
    window.advance(NOW).expect("monotonic tick");
    window
}

/// `required_window` plus enough committed fast samples to judge fast latency.
fn healthy_window() -> Window {
    let mut window = empty_window();
    fill_required(&mut window);
    record(&mut window, NOW - 2, committed());
    record(&mut window, NOW - 1, committed());
    window.advance(NOW).expect("monotonic tick");
    window
}

fn available() -> crate::acceleration::compose::PathAvailability {
    crate::acceleration::compose::PathAvailability {
        base_available: true,
        fast_available: true,
    }
}

fn decide(profile: &Profile, window: &Window) -> Decision {
    crate::acceleration::helm::route(profile, window, available())
}

fn original(reason: Reason) -> Decision {
    Decision {
        choice: Choice::OriginalOnly,
        reason,
    }
}

fn denied(reason: Reason) -> Decision {
    Decision {
        choice: Choice::Deny,
        reason,
    }
}

fn fast_attempt(reason: Reason) -> Decision {
    Decision {
        choice: Choice::FastAttempt,
        reason,
    }
}
