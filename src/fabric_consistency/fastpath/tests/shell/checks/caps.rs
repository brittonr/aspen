//! The caps of the time port and the telemetry shell: a duration or clock reading at or past the
//! time port's horizon is its last tick, an in-flight count past its bound is the bound, and
//! resource use at or past its bound is full use, never more.

type Clock = crate::fabric_consistency::fastpath::shell::FastPathTicker;
type Telemetry = crate::fabric_consistency::fastpath::shell::FastPathMeter;
type Observation = molten_fastpath_core::acceleration::helm::gauge::Observation;

const HORIZON_SECS: u64 = crate::fabric_consistency::fastpath::shell::TICK_HORIZON_SECS;
const MAX_TICKS: u64 = crate::fabric_consistency::fastpath::shell::MAX_TICKS;
const FULL: u32 = crate::fabric_consistency::fastpath::shell::FULL_RESOURCE_PERMILLE;
const MICRO: std::time::Duration = std::time::Duration::from_micros(1);
const BOUND: u32 = 4;

fn ticks(duration: std::time::Duration) -> u64 {
    crate::fabric_consistency::fastpath::shell::ticks(duration)
}

fn permille(load: crate::fabric_consistency::fastpath::shell::InflightLoad) -> u32 {
    crate::fabric_consistency::fastpath::shell::resource_permille(load)
}

fn inflight(count: usize, bound: u32) -> u32 {
    crate::fabric_consistency::fastpath::shell::capped_inflight(count, bound)
}

// r[verify molten.consensus.long_running_service_bounds]
#[test]
fn durations_count_whole_microseconds_below_the_horizon() {
    assert_eq!(ticks(std::time::Duration::ZERO), 0);
    assert_eq!(ticks(std::time::Duration::from_nanos(1_999)), 1, "a partial microsecond is dropped");
    assert_eq!(ticks(std::time::Duration::from_millis(1_500)), 1_500_000);
    assert_eq!(ticks(std::time::Duration::from_secs(HORIZON_SECS) - MICRO), MAX_TICKS - 1);
}

// r[verify molten.consensus.long_running_service_bounds]
#[test]
fn durations_at_or_past_the_horizon_cap_at_the_last_tick() {
    assert_eq!(ticks(std::time::Duration::from_secs(HORIZON_SECS)), MAX_TICKS);
    assert_eq!(ticks(std::time::Duration::from_secs(HORIZON_SECS + 1)), MAX_TICKS);
    assert_eq!(ticks(std::time::Duration::MAX), MAX_TICKS);
}

// r[verify molten.consensus.long_running_service_bounds]
#[test]
fn a_clock_past_the_horizon_reads_the_last_tick() {
    let clock = Clock::new(super::super::supervised::rig::scripted_clock);
    assert_eq!(clock.tick(), 0);
    super::super::supervised::rig::advance(std::time::Duration::from_secs(HORIZON_SECS) - MICRO);
    assert_eq!(clock.tick(), MAX_TICKS - 1, "the last tick before the horizon still counts");
    super::super::supervised::rig::advance(std::time::Duration::from_secs(1));
    assert_eq!(clock.tick(), MAX_TICKS, "past the horizon the time port stays at its last tick");
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn an_inflight_count_within_its_bound_is_reported_as_is() {
    assert_eq!(inflight(0, BOUND), 0);
    assert_eq!(inflight(3, BOUND), 3);
    assert_eq!(inflight(4, BOUND), BOUND);
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn an_inflight_count_past_its_bound_clamps_at_the_bound() {
    assert_eq!(inflight(5, BOUND), BOUND);
    assert_eq!(inflight(usize::MAX, BOUND), BOUND, "a count past u32 is the bound too");
    assert_eq!(inflight(1, 0), 0, "a zero bound admits no attempt");
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn resource_use_scales_below_its_bound() {
    type Load = crate::fabric_consistency::fastpath::shell::InflightLoad;
    assert_eq!(
        permille(Load {
            inflight: 0,
            bound: BOUND
        }),
        0
    );
    assert_eq!(
        permille(Load {
            inflight: 1,
            bound: BOUND
        }),
        250
    );
    assert_eq!(
        permille(Load {
            inflight: 3,
            bound: BOUND
        }),
        750
    );
    assert_eq!(
        permille(Load {
            inflight: u32::MAX - 1,
            bound: u32::MAX
        }),
        FULL - 1,
        "just under the bound is just under full"
    );
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn resource_use_at_or_past_its_bound_clamps_at_full() {
    type Load = crate::fabric_consistency::fastpath::shell::InflightLoad;
    assert_eq!(
        permille(Load {
            inflight: BOUND,
            bound: BOUND
        }),
        FULL
    );
    assert_eq!(
        permille(Load {
            inflight: BOUND + 1,
            bound: BOUND
        }),
        FULL,
        "past the bound is full use, not more"
    );
    assert_eq!(
        permille(Load {
            inflight: u32::MAX,
            bound: 1
        }),
        FULL
    );
    assert_eq!(permille(Load { inflight: 0, bound: 0 }), FULL, "a zero bound is always full");
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn a_resource_sample_past_its_bound_reports_full_use() {
    let clock = Clock::new(super::super::supervised::rig::scripted_clock);
    let mut telemetry = Telemetry::new(clock, std::time::Duration::from_millis(1)).expect("telemetry");
    let load = crate::fabric_consistency::fastpath::shell::InflightLoad {
        inflight: BOUND + 1,
        bound: BOUND,
    };
    assert_eq!(telemetry.sample(crate::fabric_consistency::fastpath::shell::SampleHealth::Healthy, load), vec![
        Observation::FastHealth { healthy: true },
        Observation::Resource {
            inflight_fast_attempts: BOUND + 1,
            fast_resource_permille: FULL,
        },
    ]);
}
