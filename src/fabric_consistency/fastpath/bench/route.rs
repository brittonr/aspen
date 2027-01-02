//! The routes a benchmark child runs: the fixed route of the live tests, which attempts the fast
//! path for every command (the fixed-attempt diagnostic arm), or the adaptive loopback routing
//! profile over the shell's measured telemetry (the adaptive arm).
//!
//! The adaptive profile mirrors `adaptive_loopback` (`adaptive-loopback-routing-v1`) in
//! `config/consensus-fastpath/routing-profile.ncl`, which stays disabled there; only this loopback
//! harness arm enables it. Its ticks are routing ticks of [`TICK_MICROS`] time-port microseconds
//! each (the benchmark profile's `arms.adaptive.tick_micros`), so the router sees every tick and
//! latency the shell measures divided by that scale. Its thresholds are unreviewed inputs (H3).

type Shell = super::super::codec::script::Shell;
type Profile = molten_fastpath_core::acceleration::helm::course::RoutingProfile;
type Observation = molten_fastpath_core::acceleration::helm::gauge::Observation;
type Decision = molten_fastpath_core::acceleration::helm::RouteDecision;
type Availability = molten_fastpath_core::acceleration::compose::PathAvailability;

/// Time-port microseconds per routing tick of the adaptive arm.
pub(super) const TICK_MICROS: u64 = 1_000;
pub(super) const ADAPTIVE_ROUTING_REF: &str = "adaptive-loopback-routing-v1";
const TELEMETRY_CAPACITY: u32 = 256;
const WINDOW_SPAN_TICKS: u64 = 1_000;
const MIN_SAMPLES: u32 = 8;

/// The routing port of one benchmark child.
#[octet::sealed_enum]
pub(in super::super) enum ArmSelector {
    Fixed(super::super::support::profile::FastRoute),
    Adaptive(Box<crate::fabric_consistency::fastpath::shell::HelmRouter>),
}

impl ArmSelector {
    /// The route `shell` runs: adaptive for the adaptive arm, the fixed route otherwise.
    pub(in super::super) fn for_shell(shell: Shell) -> crate::failures::Result<Self> {
        if shell != Shell::Adaptive {
            return Ok(Self::Fixed(super::super::support::profile::FastRoute));
        }
        let profile = adaptive_loopback();
        molten_fastpath_core::acceleration::helm::course::validate(&profile).map_err(crate::fabric_consistency::fastpath::failure)?;
        let topology = adaptive_policy(&profile)?.topology.clone();
        let window = molten_fastpath_core::acceleration::helm::gauge::TelemetryWindow::new(TELEMETRY_CAPACITY, topology, 0)
            .map_err(crate::fabric_consistency::fastpath::failure)?;
        Ok(Self::Adaptive(Box::new(crate::fabric_consistency::fastpath::shell::HelmRouter::new(profile, window))))
    }
}

impl crate::fabric_consistency::fastpath::shell::FastPathRouter for ArmSelector {
    fn route(&mut self, availability: Availability) -> Decision {
        match self {
            Self::Fixed(route) => route.route(availability),
            Self::Adaptive(router) => router.route(availability),
        }
    }

    fn observe(&mut self, tick: u64, observations: &[Observation]) {
        let Self::Adaptive(router) = self else {
            return;
        };
        let scaled: Vec<Observation> = observations.iter().copied().map(scale).collect();
        router.observe(tick / TICK_MICROS, &scaled);
    }
}

/// An observation with its latency in routing ticks.
pub(super) fn scale(observation: Observation) -> Observation {
    match observation {
        Observation::BaseLatency { elapsed_ticks } => Observation::BaseLatency {
            elapsed_ticks: elapsed_ticks / TICK_MICROS,
        },
        Observation::FastAttempt {
            elapsed_ticks,
            outcome,
            purpose,
        } => Observation::FastAttempt {
            elapsed_ticks: elapsed_ticks / TICK_MICROS,
            outcome,
            purpose,
        },
        Observation::FastHealth { .. } | Observation::Resource { .. } => observation,
    }
}

fn adaptive_policy(profile: &Profile) -> crate::failures::Result<&molten_fastpath_core::acceleration::helm::course::AdaptivePolicy> {
    match &profile.policy {
        molten_fastpath_core::acceleration::helm::course::RoutingPolicy::Adaptive(policy) => Ok(policy),
        molten_fastpath_core::acceleration::helm::course::RoutingPolicy::OriginalOnly => {
            Err(crate::failures::Failure::invalid_harness("the adaptive benchmark route has no adaptive policy"))
        }
    }
}

/// `adaptive_loopback`, enabled for the loopback harness arm.
pub(super) fn adaptive_loopback() -> Profile {
    let window = molten_fastpath_core::acceleration::helm::course::ObservationWindow {
        span_ticks: WINDOW_SPAN_TICKS,
        min_samples: MIN_SAMPLES,
    };
    let adaptive = molten_fastpath_core::acceleration::helm::course::AdaptivePolicy {
        telemetry_slots: TELEMETRY_CAPACITY,
        windows: molten_fastpath_core::acceleration::helm::course::ObservationWindows {
            health: window,
            latency: window,
            conflict: window,
            resource: window,
            attempts: window,
        },
        attempts: molten_fastpath_core::acceleration::helm::course::AttemptBounds {
            max_fast_attempts: 128,
            max_probes: 4,
            probe_spacing_ticks: 100,
        },
        resources: molten_fastpath_core::acceleration::helm::course::ResourceThresholds {
            max_inflight_fast_attempts: 4,
            max_fast_resource_permille: 800,
        },
        latency: molten_fastpath_core::acceleration::helm::course::LatencyThresholds {
            min_base_rtt_ticks: 2,
            max_fast_to_base_permille: 900,
        },
        conflict: molten_fastpath_core::acceleration::helm::course::ConflictThresholds {
            max_conflict_permille: 50,
        },
        health: molten_fastpath_core::acceleration::helm::course::HealthRequirements {
            max_unhealthy_samples: 0,
        },
        topology: molten_fastpath_core::acceleration::helm::course::TopologyInputs {
            placement_ref: "static-three-replica-placement-v1".to_owned(),
            replica_count: 3,
            locality_ref: "loopback-single-host-v1".to_owned(),
        },
        backoff: molten_fastpath_core::acceleration::helm::course::BackoffPolicy {
            lookback_ticks: WINDOW_SPAN_TICKS,
            initial_ticks: 100,
            max_ticks: 1_600,
            multiplier: 2,
        },
        on_missing_telemetry: molten_fastpath_core::acceleration::helm::course::MissingTelemetryPolicy::OriginalOnly,
    };
    debug_assert_eq!(adaptive.topology.replica_count, 3);
    debug_assert!(adaptive.attempts.max_fast_attempts > 0);
    Profile {
        identity: molten_fastpath_core::acceleration::helm::course::RoutingIdentity {
            routing_id: ADAPTIVE_ROUTING_REF.to_owned(),
            version: 1,
        },
        enablement: molten_fastpath_core::acceleration::helm::course::RoutingEnablement::Enabled,
        policy: molten_fastpath_core::acceleration::helm::course::RoutingPolicy::Adaptive(Box::new(adaptive)),
        ..molten_fastpath_core::acceleration::helm::course::original_only_profile()
    }
}
