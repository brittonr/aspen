//! Route decisions for conflict observations, backoff, attempt and probe bounds, the base-latency
//! topology input, and the fast/base latency ratio, each with its passing boundary.

type Reason = super::Reason;
type Outcome = super::Outcome;
type Purpose = super::Purpose;

fn conflict() -> super::Observation {
    super::fast(super::FAST_LATENCY, Outcome::Conflict, Purpose::Routed)
}

fn probe() -> super::Observation {
    super::fast(super::FAST_LATENCY, Outcome::Committed, Purpose::Probe)
}

fn healthy_plus(observations: &[super::Observation]) -> super::Window {
    let mut window = super::healthy_window();
    for observation in observations {
        super::record(&mut window, super::NOW, *observation);
    }
    window
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn conflict_rate_above_the_threshold_routes_original() {
    let over = healthy_plus(&[conflict()]);
    assert_eq!(super::decide(&super::profile(), &over), super::original(Reason::ConflictRate));
    let at_rate = healthy_plus(&[super::committed(), conflict()]);
    assert_eq!(super::decide(&super::profile(), &at_rate), super::fast_attempt(Reason::WithinPolicy));
}

/// Too few fast attempts to judge a conflict rate leave the decision to the bounded probe.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn conflict_rate_needs_its_minimum_samples() {
    let mut window = super::required_window();
    super::record(&mut window, super::NOW, conflict());
    assert_eq!(super::decide(&super::profile(), &window), super::fast_attempt(Reason::Probe));
}

fn saturated_at(ticks: &[u64]) -> super::Window {
    let mut window = super::empty_window();
    for tick in ticks {
        super::record(
            &mut window,
            *tick,
            super::resource(super::ResourceLoad {
                inflight_fast_attempts: 1,
                fast_resource_permille: super::MAX_PERMILLE + 1,
            }),
        );
    }
    let fresh = super::healthy_window();
    for sample in fresh.samples() {
        super::record(&mut window, sample.tick, sample.observation);
    }
    window.advance(super::NOW).expect("monotonic tick");
    window
}

/// Saturation that has left the resource window still backs off fast attempts, exponentially in
/// the saturation samples within the lookback and capped at the declared maximum.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn saturation_backs_off_exponentially_up_to_the_bound() {
    let latest = super::NOW - super::SPAN - 1;
    let cases = [
        (alloc::vec![latest], latest + super::INITIAL_BACKOFF),
        (alloc::vec![latest - 1, latest], latest + 2 * super::INITIAL_BACKOFF),
        (alloc::vec![latest - 2, latest - 1, latest], latest + super::MAX_BACKOFF),
    ];
    for (ticks, until_tick) in cases {
        let decision = super::decide(&super::profile(), &saturated_at(&ticks));
        assert_eq!(decision, super::original(Reason::BackingOff { until_tick }), "{ticks:?}");
    }
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn elapsed_or_out_of_lookback_backoff_resumes_fast_attempts() {
    let elapsed = super::NOW - super::INITIAL_BACKOFF;
    let decision = super::decide(&super::profile(), &saturated_at(&[elapsed]));
    assert_eq!(decision, super::fast_attempt(Reason::WithinPolicy));
    let long_backoff = 2 * super::LOOKBACK;
    let long = super::with_policy(|policy| {
        policy.backoff.initial_ticks = 2 * super::LOOKBACK;
        policy.backoff.max_ticks = 2 * super::LOOKBACK;
    });
    let remembered = super::NOW - super::LOOKBACK + 1;
    let until_tick = remembered + long_backoff;
    let decision = super::decide(&long, &saturated_at(&[remembered]));
    assert_eq!(decision, super::original(Reason::BackingOff { until_tick }));
    let forgotten = super::NOW - super::LOOKBACK;
    let decision = super::decide(&long, &saturated_at(&[forgotten]));
    assert_eq!(decision, super::fast_attempt(Reason::WithinPolicy));
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn attempt_bound_routes_original_once_exhausted() {
    let below = healthy_plus(&[super::committed(); 5]);
    assert_eq!(super::decide(&super::profile(), &below), super::fast_attempt(Reason::WithinPolicy));
    let exhausted = healthy_plus(&[super::committed(); 6]);
    assert_eq!(super::decide(&super::profile(), &exhausted), super::original(Reason::AttemptBound));
}

/// The fast path is attempted only where the declared base latency says round trips dominate.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn base_latency_below_the_topology_threshold_routes_original() {
    let demanding = super::with_policy(|policy| policy.latency.min_base_rtt_ticks = super::BASE_LATENCY + 1);
    let decision = super::decide(&demanding, &super::healthy_window());
    assert_eq!(decision, super::original(Reason::BaseLatencyBelowThreshold));
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn fast_path_slower_than_the_declared_ratio_routes_original() {
    let mut slower = super::required_window();
    let slow = super::fast(super::FAST_LATENCY + 1, Outcome::Committed, Purpose::Routed);
    super::record(&mut slower, super::NOW, slow);
    super::record(&mut slower, super::NOW, slow);
    assert_eq!(super::decide(&super::profile(), &slower), super::original(Reason::FastSlowerThanBase));
}

/// Without fast-latency evidence only spaced probes within the probe bound attempt the fast path.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn probes_are_spaced_and_bounded() {
    let unprobed = super::required_window();
    assert_eq!(super::decide(&super::profile(), &unprobed), super::fast_attempt(Reason::Probe));
    let mut too_soon = super::required_window();
    super::record(&mut too_soon, super::NOW, probe());
    assert_eq!(super::decide(&super::profile(), &too_soon), super::original(Reason::ProbeBound));
    let mut spaced = super::empty_window();
    super::record(&mut spaced, super::NOW - super::PROBE_INTERVAL, probe());
    super::fill_required(&mut spaced);
    spaced.advance(super::NOW).expect("monotonic tick");
    assert_eq!(super::decide(&super::profile(), &spaced), super::fast_attempt(Reason::Probe));
    let one_probe = super::with_policy(|policy| policy.attempts.max_probes = 1);
    assert_eq!(super::decide(&one_probe, &spaced), super::original(Reason::ProbeBound));
}
