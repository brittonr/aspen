//! The shell's time port: an injected monotonic clock, as the direct-stream API takes it.
//!
//! Nothing in the shell or its core reads ambient time. The owner hands the service a
//! `fn() -> Instant` (the process's monotonic clock in a process, a scripted clock in a test), and
//! every telemetry window, latency sample, backoff, and drain deadline is a tick of this port:
//! whole microseconds since the port was created, so a latency in ticks is a latency in
//! microseconds.

#[derive(Clone, Copy)]
pub struct FastPathTicker {
    clock: fn() -> std::time::Instant,
    origin: std::time::Instant,
}

impl std::fmt::Debug for FastPathTicker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("FastPathTicker").field("origin", &self.origin).finish_non_exhaustive()
    }
}

impl FastPathTicker {
    /// A time port over `clock`, whose tick zero is now.
    pub fn new(clock: fn() -> std::time::Instant) -> Self {
        Self { clock, origin: clock() }
    }

    /// The current tick. A clock that stepped back before the origin reads as tick zero, and a
    /// reading past the time port's horizon reads as [`MAX_TICKS`].
    pub fn tick(&self) -> u64 {
        ticks((self.clock)().saturating_duration_since(self.origin))
    }
}

const MICROS_PER_SECOND: u64 = 1_000_000;
/// The time port's horizon in whole seconds: one hundred Julian years.
pub const TICK_HORIZON_SECS: u64 = 3_155_760_000;
/// The largest tick the time port reads: its horizon in microseconds.
pub const MAX_TICKS: u64 = TICK_HORIZON_SECS * MICROS_PER_SECOND;

/// A typed duration in ticks of the time port, capped at its horizon: a duration of
/// [`TICK_HORIZON_SECS`] or longer is [`MAX_TICKS`].
pub fn ticks(duration: std::time::Duration) -> u64 {
    let secs = duration.as_secs();
    if secs >= TICK_HORIZON_SECS {
        return MAX_TICKS;
    }
    // Below the horizon, `secs * 10^6 + micros` stays under `MAX_TICKS`, far inside `u64`.
    secs.saturating_mul(MICROS_PER_SECOND).saturating_add(u64::from(duration.subsec_micros()))
}
