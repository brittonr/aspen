//! The thin telemetry shell: measured outcomes of the live fast path, timestamped by the time port,
//! in bounded ring buffers, fed to the routing port and summarized into aggregate evidence.
//!
//! A fast latency is the time from a submission entering the service to its fast commit; a base
//! latency is the time to the base log's commit of the same submission, measured whichever path
//! delivered it. Attempt outcomes (committed, conflict, fallback) and health and resource samples
//! feed `helm::route` through the routing port; health and resource are sampled at most once per
//! sample interval, so a busy step loop cannot flood the router's bounded window. Nothing here is
//! a performance claim: samples come from whatever environment runs the shell.

type Observation = molten_fastpath_core::acceleration::helm::gauge::Observation;
type Summary = molten_fastpath_core::acceleration::ledger::LatencySummary;

/// Latency samples each ring keeps; the oldest is evicted first.
pub const MAX_LATENCY_SAMPLES: usize = 256;
/// Submissions awaiting a measured outcome; past it the oldest submission goes unmeasured.
pub const MAX_MEASURED_SUBMISSIONS: usize = 1_024;
/// Resource use at a full in-flight bound, in permille.
pub const FULL_RESOURCE_PERMILLE: u32 = 1_000;
const MEDIAN_PERCENT: usize = 50;
const TAIL_PERCENT: usize = 99;
const WHOLE_PERCENT: usize = 100;

/// Observed health of the fast path for one metered sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SampleHealth {
    Healthy,
    Degraded,
}

impl SampleHealth {
    pub const fn is_healthy(self) -> bool {
        matches!(self, Self::Healthy)
    }
}

impl From<bool> for SampleHealth {
    fn from(is_healthy: bool) -> Self {
        if is_healthy { Self::Healthy } else { Self::Degraded }
    }
}

/// In-flight fast-attempt count paired with its configured bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InflightLoad {
    pub inflight: u32,
    pub bound: u32,
}

/// Outcome counts of one telemetry window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowCounts {
    pub fast_commits: u64,
    pub conflicts: u64,
    pub fallbacks: u64,
    pub original_commits: u64,
    /// Outcomes whose submission time was not retained, so no latency was measured.
    pub unmeasured: u64,
}

/// One closed telemetry window: its ticks, latency summaries, and outcome counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowSummary {
    pub first_tick: u64,
    pub last_tick: u64,
    pub fast_latency: Summary,
    pub base_latency: Summary,
    pub counts: WindowCounts,
}

#[derive(Debug)]
pub struct FastPathMeter {
    clock: super::super::FastPathTicker,
    sample_cadence_ticks: u64,
    last_sample: Option<u64>,
    submitted: std::collections::BTreeMap<String, u64>,
    fast: std::collections::VecDeque<u64>,
    base: std::collections::VecDeque<u64>,
    counts: WindowCounts,
    window_start: u64,
}

impl FastPathMeter {
    /// Telemetry over `clock`, sampling health and resources at most once per `sample_interval`.
    pub fn new(
        clock: super::super::FastPathTicker,
        sample_interval: std::time::Duration,
    ) -> crate::failures::Result<Self> {
        let sample_cadence_ticks = super::clock::ticks(sample_interval);
        if sample_cadence_ticks == 0 {
            return Err(crate::failures::Failure::invalid_harness(
                "fast-path telemetry sample interval must be at least one tick",
            ));
        }
        Ok(Self {
            clock,
            sample_cadence_ticks,
            last_sample: None,
            submitted: std::collections::BTreeMap::new(),
            fast: std::collections::VecDeque::with_capacity(MAX_LATENCY_SAMPLES),
            base: std::collections::VecDeque::with_capacity(MAX_LATENCY_SAMPLES),
            counts: WindowCounts::default(),
            window_start: clock.tick(),
        })
    }

    pub fn tick(&self) -> u64 {
        self.clock.tick()
    }

    /// Retained fast latency samples; tests inspect the ring bound through it.
    #[cfg(test)]
    pub(crate) fn fast_samples(&self) -> usize {
        self.fast.len()
    }

    #[cfg(test)]
    pub(crate) fn base_samples(&self) -> usize {
        self.base.len()
    }

    #[cfg(test)]
    pub(crate) fn pending(&self) -> usize {
        self.submitted.len()
    }

    pub fn counts(&self) -> WindowCounts {
        self.counts
    }

    /// A submission entered the service now.
    pub fn submitted(&mut self, request_ref: &str) {
        if self.submitted.len() >= MAX_MEASURED_SUBMISSIONS && !self.submitted.contains_key(request_ref) {
            let oldest = self.submitted.iter().min_by_key(|(_, tick)| **tick).map(|(oldest, _)| oldest.clone());
            if let Some(oldest) = oldest {
                self.submitted.remove(&oldest);
                self.counts.unmeasured = self.counts.unmeasured.saturating_add(1);
            }
        }
        self.submitted.insert(request_ref.to_owned(), self.tick());
    }

    /// A submission resolved without a commit: nothing is left to measure.
    pub fn forget(&mut self, request_ref: &str) {
        self.submitted.remove(request_ref);
    }

    /// Measure one path observation of the leader and return what the routing port observes.
    // r[impl molten.consensus.fast_path_acceleration.adaptive_policy]
    pub fn observe_path(&mut self, observation: &super::super::PathObservation) -> Option<Observation> {
        let super::super::PathOutcome::Fast { outcome, purpose } = observation.outcome else {
            return self.committed_original(&observation.request_ref);
        };
        let elapsed_ticks = self.latency(&observation.request_ref, false)?;
        self.record_fast(outcome, elapsed_ticks);
        Some(Observation::FastAttempt {
            elapsed_ticks,
            outcome,
            purpose,
        })
    }

    fn record_fast(
        &mut self,
        outcome: molten_fastpath_core::acceleration::helm::gauge::FastOutcome,
        elapsed_ticks: u64,
    ) {
        let counts = &mut self.counts;
        match outcome {
            molten_fastpath_core::acceleration::helm::gauge::FastOutcome::Committed => {
                counts.fast_commits = counts.fast_commits.saturating_add(1);
                push(&mut self.fast, elapsed_ticks);
            }
            molten_fastpath_core::acceleration::helm::gauge::FastOutcome::Conflict => {
                counts.conflicts = counts.conflicts.saturating_add(1);
                counts.fallbacks = counts.fallbacks.saturating_add(1);
            }
            molten_fastpath_core::acceleration::helm::gauge::FastOutcome::Fallback => {
                counts.fallbacks = counts.fallbacks.saturating_add(1);
            }
        }
    }

    /// The base log committed `request_ref`: one base latency sample.
    pub fn committed_original(&mut self, request_ref: &str) -> Option<Observation> {
        let elapsed_ticks = self.latency(request_ref, true)?;
        self.counts.original_commits = self.counts.original_commits.saturating_add(1);
        push(&mut self.base, elapsed_ticks);
        Some(Observation::BaseLatency { elapsed_ticks })
    }

    /// The health and resource samples due now: none until a sample interval has passed.
    // r[impl molten.consensus.fast_path_acceleration.adaptive_policy]
    pub fn sample(&mut self, health: SampleHealth, load: InflightLoad) -> Vec<Observation> {
        let now = self.tick();
        if self.last_sample.is_some_and(|last| now.saturating_sub(last) < self.sample_cadence_ticks) {
            return Vec::new();
        }
        self.last_sample = Some(now);
        vec![
            Observation::FastHealth {
                healthy: health.is_healthy(),
            },
            Observation::Resource {
                inflight_fast_attempts: load.inflight,
                fast_resource_permille: resource_permille(load),
            },
        ]
    }

    /// Close the current window: its latency summaries and counts, then start the next one now.
    // r[impl molten.consensus.fast_path_acceleration.evidence]
    pub fn take_window(&mut self) -> crate::failures::Result<WindowSummary> {
        let last_tick = self.tick();
        let summary = WindowSummary {
            first_tick: self.window_start.min(last_tick),
            last_tick,
            fast_latency: latency_summary(&self.fast)?,
            base_latency: latency_summary(&self.base)?,
            counts: std::mem::take(&mut self.counts),
        };
        self.fast.clear();
        self.base.clear();
        self.window_start = last_tick;
        Ok(summary)
    }

    /// Ticks since `request_ref` was submitted; a base commit ends its measurement.
    fn latency(&mut self, request_ref: &str, is_final: bool) -> Option<u64> {
        let submitted = if is_final {
            self.submitted.remove(request_ref)
        } else {
            self.submitted.get(request_ref).copied()
        };
        let Some(submitted) = submitted else {
            self.counts.unmeasured = self.counts.unmeasured.saturating_add(1);
            return None;
        };
        Some(self.tick().saturating_sub(submitted))
    }
}

fn push(ring: &mut std::collections::VecDeque<u64>, sample: u64) {
    if ring.len() >= MAX_LATENCY_SAMPLES {
        ring.pop_front();
    }
    ring.push_back(sample);
}

/// The in-flight count of fast attempts as the routing port sees it, capped at `bound`: the leader
/// admits an attempt only below its bound, so a count at or past it, or past `u32`, is the bound.
pub(crate) fn capped_inflight(inflight: usize, bound: u32) -> u32 {
    u32::try_from(inflight).map_or(bound, |inflight| inflight.min(bound))
}

/// Fast-path resource use of `load.inflight` attempts in permille of `load.bound`, capped at
/// [`FULL_RESOURCE_PERMILLE`]: a count at or past its bound, or any count against a zero bound, is
/// full use, which backs the routing port off.
pub fn resource_permille(load: InflightLoad) -> u32 {
    if load.inflight >= load.bound {
        return FULL_RESOURCE_PERMILLE;
    }
    let scaled = u64::from(load.inflight).saturating_mul(u64::from(FULL_RESOURCE_PERMILLE));
    // Below a non-zero bound the use stays under full use, so it always fits `u32`.
    scaled
        .checked_div(u64::from(load.bound))
        .and_then(|permille| u32::try_from(permille).ok())
        .map_or(FULL_RESOURCE_PERMILLE, |permille| permille.min(FULL_RESOURCE_PERMILLE))
}

/// Nearest-rank median and 99th percentile of the retained samples, in ticks (microseconds).
pub fn latency_summary(ring: &std::collections::VecDeque<u64>) -> crate::failures::Result<Summary> {
    let samples = u64::try_from(ring.len())
        .map_err(|_| crate::failures::Failure::invalid_harness("fast-path latency sample count exceeds u64"))?;
    let mut sorted: Vec<u64> = ring.iter().copied().collect();
    sorted.sort_unstable();
    let rank = |percent: usize| {
        let last = sorted.len().saturating_sub(1);
        sorted.get(last.saturating_mul(percent) / WHOLE_PERCENT).copied().unwrap_or(0)
    };
    Ok(Summary {
        samples,
        p50_micros: rank(MEDIAN_PERCENT),
        p99_micros: rank(TAIL_PERCENT),
    })
}
