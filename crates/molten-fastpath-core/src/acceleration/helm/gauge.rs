//! A bounded telemetry window timestamped by caller-supplied ticks.
//!
//! The window never reads a clock: the shell advances it with monotonic ticks and feeds it
//! observations. It holds at most `capacity` samples and evicts the oldest first, so a burst of
//! one kind can push out another; the routing core then sees that kind as missing and fails safe.

type Issue = super::course::RoutingIssue;

/// How a fast attempt ended, as the shell observed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FastOutcome {
    Committed,
    Conflict,
    Fallback,
}

/// Whether a fast attempt was routed by policy or was a bounded probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptPurpose {
    Routed,
    Probe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Observation {
    FastHealth {
        healthy: bool,
    },
    Resource {
        inflight_fast_attempts: u32,
        fast_resource_permille: u32,
    },
    BaseLatency {
        elapsed_ticks: u64,
    },
    FastAttempt {
        elapsed_ticks: u64,
        outcome: FastOutcome,
        purpose: AttemptPurpose,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub tick: u64,
    pub observation: Observation,
}

#[derive(Debug, Clone)]
pub struct TelemetryWindow {
    max_samples: u32,
    retained: usize,
    now: u64,
    topology: super::course::TopologyInputs,
    samples: alloc::collections::VecDeque<Sample>,
}

impl TelemetryWindow {
    /// An empty window of `max_samples` samples gathered on `topology`, starting at tick `now`.
    pub fn new(max_samples: u32, topology: super::course::TopologyInputs, now: u64) -> Result<Self, Issue> {
        let retained = usize::try_from(max_samples)
            .ok()
            .filter(|retained| *retained > 0)
            .ok_or(Issue::OutOfRange("telemetry_capacity"))?;
        Ok(Self {
            max_samples,
            retained,
            now,
            topology,
            samples: alloc::collections::VecDeque::with_capacity(retained),
        })
    }

    /// Moves the window's clock to `tick`; a tick before the current one is rejected.
    pub fn advance(&mut self, tick: u64) -> Result<(), Issue> {
        if tick < self.now {
            return Err(Issue::TickRegressed);
        }
        self.now = tick;
        Ok(())
    }

    /// Advances to `tick` and records `observation`, evicting the oldest sample when full.
    pub fn observe(&mut self, tick: u64, observation: Observation) -> Result<(), Issue> {
        self.advance(tick)?;
        if self.samples.len() == self.retained {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample { tick, observation });
        Ok(())
    }

    pub fn now(&self) -> u64 {
        self.now
    }

    pub fn capacity(&self) -> u32 {
        self.max_samples
    }

    pub fn topology(&self) -> &super::course::TopologyInputs {
        &self.topology
    }

    pub fn samples(&self) -> impl DoubleEndedIterator<Item = &Sample> {
        self.samples.iter()
    }

    /// Observations younger than `span_ticks` at the current tick, oldest first.
    pub(super) fn recent(&self, span_ticks: u64) -> impl DoubleEndedIterator<Item = &Observation> {
        self.recent_samples(span_ticks).map(|sample| &sample.observation)
    }

    /// Samples younger than `span_ticks` at the current tick, with their ticks, oldest first.
    pub(super) fn recent_samples(&self, span_ticks: u64) -> impl DoubleEndedIterator<Item = &Sample> {
        let now = self.now;
        self.samples.iter().filter(move |sample| now.saturating_sub(sample.tick) < span_ticks)
    }
}
