//! The telemetry window: positive capacity, monotonic caller ticks, and oldest-first eviction
//! that fails safe when a burst pushes out required observations.

type Issue = super::Issue;

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn window_requires_a_positive_capacity() {
    let issue = super::Window::new(0, super::topology(), 0).expect_err("zero capacity");
    assert_eq!(issue, Issue::OutOfRange("telemetry_capacity"));
    assert_eq!(super::empty_window().capacity(), super::CAPACITY);
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn window_rejects_regressed_ticks_and_accepts_equal_ones() {
    let mut window = super::empty_window();
    super::record(&mut window, super::NOW, super::health(true));
    assert_eq!(window.observe(super::NOW, super::health(true)), Ok(()));
    assert_eq!(window.observe(super::NOW - 1, super::health(true)), Err(Issue::TickRegressed));
    assert_eq!(window.advance(super::NOW - 1), Err(Issue::TickRegressed));
    assert_eq!(window.now(), super::NOW);
    assert_eq!(window.samples().count(), 2);
}

// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn window_evicts_the_oldest_sample_at_capacity() {
    let mut window = super::Window::new(3, super::topology(), 0).expect("positive capacity");
    for tick in 0..5 {
        super::record(&mut window, tick, super::base(tick));
    }
    let ticks: alloc::vec::Vec<u64> = window.samples().map(|sample| sample.tick).collect();
    assert_eq!(ticks, [2, 3, 4]);
}

/// A burst of fast attempts that evicts every health sample makes health missing, not healthy.
// r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
#[test]
fn burst_eviction_of_required_telemetry_fails_safe() {
    let mut window = super::healthy_window();
    for _ in 0..super::CAPACITY {
        super::record(&mut window, super::NOW, super::committed());
    }
    let reason = super::Reason::MissingTelemetry(super::Kind::Health);
    assert_eq!(super::decide(&super::profile(), &window), super::original(reason));
}
