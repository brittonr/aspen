//! The time port and the telemetry shell: latency measured from the injected clock into bounded
//! rings, health and resource sampled at most once per interval, and `helm::route` fed from those
//! measurements. Missing or stale telemetry routes original-only or denies, saturation backs off,
//! and fresh telemetry lets a bounded probe through.

type Telemetry = crate::fabric_consistency::fastpath::shell::FastPathMeter;
type Observation = molten_fastpath_core::acceleration::helm::gauge::Observation;
type Outcome = molten_fastpath_core::acceleration::helm::gauge::FastOutcome;
type Purpose = molten_fastpath_core::acceleration::helm::gauge::AttemptPurpose;
type Choice = molten_fastpath_core::acceleration::helm::RouteChoice;
type Reason = molten_fastpath_core::acceleration::helm::RouteReason;
type Kind = molten_fastpath_core::acceleration::helm::TelemetryKind;
pub(in super::super) type Missing = molten_fastpath_core::acceleration::helm::course::MissingTelemetryPolicy;
type Router = crate::fabric_consistency::fastpath::shell::HelmRouter;
type Path = crate::fabric_consistency::fastpath::shell::PathObservation;
type Load = crate::fabric_consistency::fastpath::shell::InflightLoad;

const CAPACITY: u32 = 256;
/// Every observation window spans 100 ms of the time port.
const SPAN_MICROS: u64 = 100_000;
const MIN_SAMPLES: u32 = 2;
const MIN_BASE_LATENCY_MICROS: u64 = 1_000;
const MAX_PERMILLE: u32 = 800;
const INFLIGHT_BOUND: u32 = 4;
const BACKOFF_MICROS: u64 = 200_000;
const MILLI: std::time::Duration = std::time::Duration::from_millis(1);

fn topology() -> molten_fastpath_core::acceleration::helm::course::TopologyInputs {
    molten_fastpath_core::acceleration::helm::course::TopologyInputs {
        placement_ref: "static-three-replica-placement-v1".to_owned(),
        replica_count: 3,
        locality_ref: "loopback-single-host-v1".to_owned(),
    }
}

/// An enabled adaptive profile in ticks of the time port (microseconds); its thresholds are test
/// data, not reviewed values.
fn profile(on_missing: Missing) -> molten_fastpath_core::acceleration::helm::course::RoutingProfile {
    let window = molten_fastpath_core::acceleration::helm::course::ObservationWindow {
        span_ticks: SPAN_MICROS,
        min_samples: MIN_SAMPLES,
    };
    let adaptive = molten_fastpath_core::acceleration::helm::course::AdaptivePolicy {
        telemetry_slots: CAPACITY,
        windows: molten_fastpath_core::acceleration::helm::course::ObservationWindows {
            health: window,
            latency: window,
            conflict: window,
            resource: window,
            attempts: window,
        },
        attempts: molten_fastpath_core::acceleration::helm::course::AttemptBounds {
            max_fast_attempts: 8,
            max_probes: 2,
            probe_spacing_ticks: 1,
        },
        resources: molten_fastpath_core::acceleration::helm::course::ResourceThresholds {
            max_inflight_fast_attempts: INFLIGHT_BOUND,
            max_fast_resource_permille: MAX_PERMILLE,
        },
        latency: molten_fastpath_core::acceleration::helm::course::LatencyThresholds {
            min_base_rtt_ticks: MIN_BASE_LATENCY_MICROS,
            max_fast_to_base_permille: 1_000,
        },
        conflict: molten_fastpath_core::acceleration::helm::course::ConflictThresholds {
            max_conflict_permille: 250,
        },
        health: molten_fastpath_core::acceleration::helm::course::HealthRequirements {
            max_unhealthy_samples: 0,
        },
        topology: topology(),
        backoff: molten_fastpath_core::acceleration::helm::course::BackoffPolicy {
            lookback_ticks: 10 * SPAN_MICROS,
            initial_ticks: BACKOFF_MICROS,
            max_ticks: 2 * BACKOFF_MICROS,
            multiplier: 2,
        },
        on_missing_telemetry: on_missing,
    };
    debug_assert!(adaptive.telemetry_slots > 0);
    debug_assert_eq!(adaptive.attempts.max_fast_attempts, 8);
    molten_fastpath_core::acceleration::helm::course::RoutingProfile {
        identity: molten_fastpath_core::acceleration::helm::course::RoutingIdentity {
            routing_id: "adaptive-shell-test-routing-v1".to_owned(),
            version: 1,
        },
        policy: molten_fastpath_core::acceleration::helm::course::RoutingPolicy::Adaptive(Box::new(adaptive)),
        ..molten_fastpath_core::acceleration::helm::course::original_only_profile()
    }
}

pub(in super::super) fn router(on_missing: Missing) -> Router {
    let window = molten_fastpath_core::acceleration::helm::gauge::TelemetryWindow::new(CAPACITY, topology(), 0)
        .expect("positive capacity");
    Router::new(profile(on_missing), window)
}

fn telemetry() -> Telemetry {
    let clock = crate::fabric_consistency::fastpath::shell::FastPathTicker::new(super::rig::scripted_clock);
    Telemetry::new(clock, MILLI).expect("telemetry")
}

fn path(request_ref: &str, outcome: crate::fabric_consistency::fastpath::shell::PathOutcome) -> Path {
    Path {
        request_ref: request_ref.to_owned(),
        outcome,
    }
}

fn fast(outcome: Outcome) -> crate::fabric_consistency::fastpath::shell::PathOutcome {
    crate::fabric_consistency::fastpath::shell::PathOutcome::Fast {
        outcome,
        purpose: Purpose::Routed,
    }
}

fn route(router: &mut Router) -> molten_fastpath_core::acceleration::helm::RouteDecision {
    let both = molten_fastpath_core::acceleration::compose::PathAvailability {
        base_available: true,
        fast_available: true,
    };
    crate::fabric_consistency::fastpath::shell::FastPathRouter::route(router, both)
}

/// Feed `router` whatever `telemetry` samples now, plus `measured`, at the time port's tick.
fn feed(router: &mut Router, telemetry: &mut Telemetry, inflight: u32, measured: &[Observation]) {
    let mut observations = telemetry.sample(crate::fabric_consistency::fastpath::shell::SampleHealth::Healthy, Load {
        inflight,
        bound: INFLIGHT_BOUND,
    });
    observations.extend_from_slice(measured);
    crate::fabric_consistency::fastpath::shell::FastPathRouter::observe(router, telemetry.tick(), &observations);
}

/// Two base commits measured `latency` after their submissions, each a sample interval after the
/// previous one so health and resources are sampled with it.
fn measure_base(router: &mut Router, telemetry: &mut Telemetry, latency: std::time::Duration) {
    for sequence in 0..MIN_SAMPLES {
        let request_ref = format!("base-{sequence}");
        super::rig::advance(MILLI);
        telemetry.submitted(&request_ref);
        super::rig::advance(latency);
        let measured = telemetry.committed_original(&request_ref).expect("measured base commit");
        feed(router, telemetry, 0, &[measured]);
    }
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn the_time_port_measures_fast_and_base_latency_into_the_window() {
    let mut telemetry = telemetry();
    telemetry.submitted("op-1");
    super::rig::advance(5 * MILLI);
    let fast_seen = telemetry.observe_path(&path("op-1", fast(Outcome::Committed)));
    assert_eq!(
        fast_seen,
        Some(Observation::FastAttempt {
            elapsed_ticks: 5_000,
            outcome: Outcome::Committed,
            purpose: Purpose::Routed,
        })
    );
    super::rig::advance(3 * MILLI);
    let original = crate::fabric_consistency::fastpath::shell::PathOutcome::Original;
    let base_seen = telemetry.observe_path(&path("op-1", original));
    assert_eq!(base_seen, Some(Observation::BaseLatency { elapsed_ticks: 8_000 }));
    assert_eq!(telemetry.pending(), 0, "a base commit ends the measurement");
    let window = telemetry.take_window().expect("window");
    assert_eq!((window.first_tick, window.last_tick), (0, 8_000));
    assert_eq!((window.fast_latency.samples, window.fast_latency.p50_micros), (1, 5_000));
    assert_eq!((window.base_latency.samples, window.base_latency.p99_micros), (1, 8_000));
    assert_eq!((window.counts.fast_commits, window.counts.original_commits), (1, 1));
    let next = telemetry.take_window().expect("next window");
    assert_eq!(next.fast_latency.samples, 0, "a closed window starts empty");
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn conflicts_and_fallbacks_count_and_unknown_submissions_go_unmeasured() {
    let mut telemetry = telemetry();
    for (request_ref, outcome) in [("conflict", Outcome::Conflict), ("fallback", Outcome::Fallback)] {
        telemetry.submitted(request_ref);
        super::rig::advance(MILLI);
        let seen = telemetry.observe_path(&path(request_ref, fast(outcome)));
        assert!(matches!(seen, Some(Observation::FastAttempt { outcome: observed, .. }) if observed == outcome));
    }
    assert_eq!(telemetry.observe_path(&path("never-submitted", fast(Outcome::Committed))), None);
    telemetry.submitted("refused");
    telemetry.forget("refused");
    let counts = telemetry.counts();
    assert_eq!((counts.conflicts, counts.fallbacks, counts.fast_commits), (1, 2, 0));
    assert_eq!(counts.unmeasured, 1);
    assert_eq!(telemetry.fast_samples(), 0, "only fast commits carry a fast latency sample");
    assert_eq!(telemetry.pending(), 2, "attempts that fell back still await their base commit");
}

// r[verify molten.consensus.long_running_service_bounds]
#[test]
fn latency_rings_and_pending_submissions_stay_bounded() {
    let mut telemetry = telemetry();
    let sample_cap = crate::fabric_consistency::fastpath::shell::MAX_LATENCY_SAMPLES;
    for sequence in 0..sample_cap + 8 {
        let request_ref = format!("op-{sequence}");
        telemetry.submitted(&request_ref);
        super::rig::advance(MILLI);
        let _measured = telemetry.committed_original(&request_ref);
    }
    assert_eq!(telemetry.base_samples(), sample_cap);
    let pending_bound = crate::fabric_consistency::fastpath::shell::MAX_MEASURED_SUBMISSIONS;
    for sequence in 0..=pending_bound {
        telemetry.submitted(&format!("pending-{sequence}"));
    }
    assert_eq!(telemetry.pending(), pending_bound);
    assert_eq!(telemetry.counts().unmeasured, 1, "the oldest pending submission goes unmeasured");
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn health_and_resources_are_sampled_at_most_once_per_interval() {
    let clock = crate::fabric_consistency::fastpath::shell::FastPathTicker::new(super::rig::scripted_clock);
    assert!(Telemetry::new(clock, std::time::Duration::ZERO).is_err(), "a zero interval is refused");
    assert!(Telemetry::new(clock, std::time::Duration::from_nanos(999)).is_err(), "under one tick is refused");
    let mut telemetry = telemetry();
    let healthy = crate::fabric_consistency::fastpath::shell::SampleHealth::Healthy;
    let degraded = crate::fabric_consistency::fastpath::shell::SampleHealth::Degraded;
    let half = Load {
        inflight: 2,
        bound: INFLIGHT_BOUND,
    };
    let expected = vec![Observation::FastHealth { healthy: true }, Observation::Resource {
        inflight_fast_attempts: 2,
        fast_resource_permille: 500,
    }];
    assert_eq!(telemetry.sample(healthy, half), expected);
    assert!(telemetry.sample(healthy, half).is_empty(), "not due within the interval");
    super::rig::advance(MILLI);
    assert_eq!(telemetry.sample(degraded, Load { inflight: 0, bound: 0 }).len(), 2, "due again after one interval");
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn missing_telemetry_routes_original_only_or_denies_per_policy() {
    for (on_missing, choice) in [
        (Missing::OriginalOnly, Choice::OriginalOnly),
        (Missing::Deny, Choice::Deny),
    ] {
        let decision = route(&mut router(on_missing));
        assert_eq!((decision.choice, decision.reason), (choice, Reason::MissingTelemetry(Kind::Health)));
    }
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn measured_telemetry_admits_a_probe_until_it_goes_stale() {
    let mut router = router(Missing::OriginalOnly);
    let mut telemetry = telemetry();
    measure_base(&mut router, &mut telemetry, 2 * MILLI);
    let probe = route(&mut router);
    assert_eq!((probe.choice, probe.reason), (Choice::FastAttempt, Reason::Probe));
    super::rig::advance(std::time::Duration::from_micros(SPAN_MICROS));
    for _ in 0..MIN_SAMPLES {
        super::rig::advance(MILLI);
        feed(&mut router, &mut telemetry, 0, &[]);
    }
    let stale = route(&mut router);
    assert_eq!(
        (stale.choice, stale.reason),
        (Choice::OriginalOnly, Reason::MissingTelemetry(Kind::BaseLatency)),
        "fresh health, stale base latency"
    );
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn a_fast_base_path_routes_original_only() {
    let mut router = router(Missing::OriginalOnly);
    let mut telemetry = telemetry();
    measure_base(&mut router, &mut telemetry, std::time::Duration::from_micros(MIN_BASE_LATENCY_MICROS - 1));
    assert_eq!(route(&mut router).reason, Reason::BaseLatencyBelowThreshold);
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn saturation_routes_original_only_and_then_backs_off() {
    let mut router = router(Missing::OriginalOnly);
    let mut telemetry = telemetry();
    feed(&mut router, &mut telemetry, INFLIGHT_BOUND, &[]);
    let saturated_at = telemetry.tick();
    measure_base(&mut router, &mut telemetry, 2 * MILLI);
    assert_eq!(route(&mut router).choice, Choice::OriginalOnly, "saturated within the resource window");
    super::rig::advance(std::time::Duration::from_micros(SPAN_MICROS));
    measure_base(&mut router, &mut telemetry, 2 * MILLI);
    let backing_off = route(&mut router);
    let until_tick = saturated_at + BACKOFF_MICROS;
    assert_eq!((backing_off.choice, backing_off.reason), (Choice::OriginalOnly, Reason::BackingOff { until_tick }));
    super::rig::advance(std::time::Duration::from_micros(BACKOFF_MICROS));
    measure_base(&mut router, &mut telemetry, 2 * MILLI);
    assert_eq!(route(&mut router).choice, Choice::FastAttempt, "the backoff has passed");
}
