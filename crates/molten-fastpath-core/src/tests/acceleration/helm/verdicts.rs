//! Route decisions for enablement, policy mode, path availability, topology and capacity binding,
//! missing or stale telemetry, health requirements, and resource thresholds.

type Reason = super::Reason;
type Availability = crate::acceleration::compose::PathAvailability;

fn decide_with(availability: Availability) -> super::Decision {
    crate::acceleration::helm::route(&super::profile(), &super::healthy_window(), availability)
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn enabled_adaptive_profile_attempts_within_policy() {
    let decision = super::decide(&super::profile(), &super::healthy_window());
    assert_eq!(decision, super::fast_attempt(Reason::WithinPolicy));
    assert!(decision.attempts_fast_path());
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn disabled_and_original_only_profiles_never_attempt() {
    let mut disabled = super::profile();
    disabled.enablement = super::Enablement::Disabled;
    assert_eq!(super::decide(&disabled, &super::healthy_window()), super::original(Reason::ProfileDisabled));
    let default_profile = crate::acceleration::helm::course::original_only_profile();
    assert_eq!(default_profile.identity.routing_id, crate::acceleration::helm::course::ORIGINAL_ONLY_ROUTING_REF);
    assert_eq!(
        super::decide(&default_profile, &super::healthy_window()),
        super::original(Reason::OriginalOnlyPolicy)
    );
}

/// A three-replica composite that lost one replica keeps its base majority but not its fast path.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn unavailable_paths_take_the_original_path() {
    let fast_lost = Availability {
        base_available: true,
        fast_available: false,
    };
    assert_eq!(decide_with(fast_lost), super::original(Reason::FastPathUnavailable));
    let base_lost = Availability {
        base_available: false,
        fast_available: true,
    };
    assert_eq!(decide_with(base_lost), super::original(Reason::BaseUnavailable));
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn telemetry_from_another_topology_or_capacity_denies() {
    for mutation in [
        (|policy: &mut super::Adaptive| policy.topology.placement_ref = "static-five-replica-placement-v1".to_owned())
            as fn(&mut super::Adaptive),
        |policy| policy.topology.replica_count = 5,
        |policy| policy.topology.locality_ref = "lan-three-host-v1".to_owned(),
    ] {
        let decision = super::decide(&super::with_policy(mutation), &super::healthy_window());
        assert_eq!(decision, super::denied(Reason::TopologyMismatch));
    }
    let resized = super::with_policy(|policy| policy.telemetry_slots = super::CAPACITY - 1);
    let decision = super::decide(&resized, &super::healthy_window());
    assert_eq!(decision, super::denied(Reason::TelemetryCapacityMismatch));
}

type ObservationFilter = fn(&super::Observation) -> bool;

fn window_without(kind: ObservationFilter) -> super::Window {
    let mut window = super::empty_window();
    for sample in super::healthy_window().samples().filter(|sample| !kind(&sample.observation)) {
        super::record(&mut window, sample.tick, sample.observation);
    }
    window.advance(super::NOW).expect("monotonic tick");
    window
}

/// Missing health, resource, or base-latency telemetry follows the explicit policy: original-only
/// or deny, and never a fast attempt.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn missing_telemetry_follows_the_explicit_policy() {
    let cases: [(super::Kind, ObservationFilter); 3] = [
        (super::Kind::Health, |observation| matches!(observation, super::Observation::FastHealth { .. })),
        (super::Kind::Resource, |observation| matches!(observation, super::Observation::Resource { .. })),
        (super::Kind::BaseLatency, |observation| {
            matches!(observation, super::Observation::BaseLatency { .. })
        }),
    ];
    let denying = super::with_policy(|policy| policy.on_missing_telemetry = super::MissingPolicy::Deny);
    for (kind, observation) in cases {
        let window = window_without(observation);
        let reason = Reason::MissingTelemetry(kind);
        assert_eq!(super::decide(&super::profile(), &window), super::original(reason));
        assert_eq!(super::decide(&denying, &window), super::denied(reason));
    }
}

/// Telemetry older than its window is stale: the same samples one span later count as missing.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn stale_telemetry_is_missing_not_healthy() {
    let mut window = super::healthy_window();
    window.advance(super::NOW + super::SPAN).expect("monotonic tick");
    let reason = Reason::MissingTelemetry(super::Kind::Health);
    assert_eq!(super::decide(&super::profile(), &window), super::original(reason));
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn unhealthy_fast_path_takes_the_original_path_within_the_declared_tolerance() {
    let mut latest_unhealthy = super::healthy_window();
    super::record(&mut latest_unhealthy, super::NOW, super::health(false));
    let unhealthy = super::original(Reason::FastPathUnhealthy);
    assert_eq!(super::decide(&super::profile(), &latest_unhealthy), unhealthy);
    let mut recovered = latest_unhealthy.clone();
    super::record(&mut recovered, super::NOW, super::health(true));
    assert_eq!(super::decide(&super::profile(), &recovered), unhealthy);
    let tolerant = super::with_policy(|policy| policy.health.max_unhealthy_samples = 1);
    assert_eq!(super::decide(&tolerant, &recovered), super::fast_attempt(Reason::WithinPolicy));
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn inflight_bound_takes_the_original_path_at_the_bound_only() {
    let mut at_bound = super::healthy_window();
    super::record(
        &mut at_bound,
        super::NOW,
        super::resource(super::ResourceLoad {
            inflight_fast_attempts: 4,
            fast_resource_permille: 100,
        }),
    );
    assert_eq!(super::decide(&super::profile(), &at_bound), super::original(Reason::InflightBound));
    let mut below = super::healthy_window();
    super::record(
        &mut below,
        super::NOW,
        super::resource(super::ResourceLoad {
            inflight_fast_attempts: 3,
            fast_resource_permille: 100,
        }),
    );
    assert_eq!(super::decide(&super::profile(), &below), super::fast_attempt(Reason::WithinPolicy));
}

/// Saturation backs off to the original path while the base path stays available and is not
/// reported unhealthy.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn saturation_takes_the_original_path_above_the_threshold_only() {
    let mut saturated = super::healthy_window();
    super::record(
        &mut saturated,
        super::NOW,
        super::resource(super::ResourceLoad {
            inflight_fast_attempts: 1,
            fast_resource_permille: super::MAX_PERMILLE + 1,
        }),
    );
    let decision = super::decide(&super::profile(), &saturated);
    assert_eq!(decision, super::original(Reason::ResourceSaturated));
    assert_ne!(decision.reason, Reason::BaseUnavailable);
    let mut at_threshold = super::healthy_window();
    super::record(
        &mut at_threshold,
        super::NOW,
        super::resource(super::ResourceLoad {
            inflight_fast_attempts: 1,
            fast_resource_permille: super::MAX_PERMILLE,
        }),
    );
    assert_eq!(super::decide(&super::profile(), &at_threshold), super::fast_attempt(Reason::WithinPolicy));
}
