//! The shell-owned coordination clock: the sealed live node monotonic clock, and deterministic
//! clocks for simulation runtimes and test fixtures. It implements the kernel's
//! [`CoordinationClockPort`].

use molten_coordination_core::time::CoordinationClockPort;

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// The shell-owned implementation of the kernel's [`CoordinationClockPort`]. Coordination never
/// reads time from requests or derives it from mutation counts: the runtime samples this clock once
/// per admitted mutation. Production code obtains a clock only from [`CoordinationClock::live`],
/// the node monotonic clock. Deterministic clocks exist for simulation runtimes
/// ([`super::new_coordination_simulation_runtime`]) and, in test builds, as fixtures.
pub struct CoordinationClock {
    pub(super) time_basis_ref: String,
    pub(super) source: ClockSource,
}

pub(super) enum ClockSource {
    Live(LiveClock),
    Deterministic(Box<dyn crate::fabric_time::TimerClockAdapter + Send>),
}

/// Sealed live clock: only [`CoordinationClock::live`] constructs one. Its ticks are nanoseconds
/// since its origin on the node monotonic source, so one reading of that source converts into every
/// live basis. It keeps the provenance its basis ref commits to: the admitted lease-clock profile,
/// the wall instant its origin was anchored at, and a process-local open sequence.
pub(super) struct LiveClock {
    origin: std::time::Instant,
    profile_ref: String,
    anchor_unix_nanos: u64,
    open_sequence: u64,
}

impl LiveClock {
    fn basis_ref(&self) -> String {
        molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
            "coordination-time-basis-v1",
            vec![
                molten_preserves_core::build::string(&self.profile_ref),
                molten_preserves_core::build::string("node-monotonic-nanos"),
                molten_preserves_core::build::u64_value(self.anchor_unix_nanos),
                molten_preserves_core::build::u64_value(self.open_sequence),
            ],
        ))
    }

    /// This basis's ticks at one reading of the node monotonic source.
    pub(super) fn ticks_at(&self, instant: std::time::Instant) -> crate::fabric::FabricPortResult<u64> {
        let elapsed = instant.checked_duration_since(self.origin).ok_or_else(|| {
            crate::fabric::FabricPortError::malformed("node monotonic reading precedes the coordination clock origin")
        })?;
        u64::try_from(elapsed.as_nanos())
            .map_err(|_| crate::fabric::FabricPortError::malformed("coordination clock ticks overflow u64 nanoseconds"))
    }
}

/// One reading of the node monotonic source, shared by every live coordination basis.
#[allow(
    tigerstyle::ambient_clock,
    reason = "the live coordination clock is the documented node monotonic capability; this is its single read of the host monotonic source"
)]
pub(super) fn read_node_monotonic_instant() -> std::time::Instant {
    std::time::Instant::now()
}

static LIVE_COORDINATION_CLOCK_OPENS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl std::fmt::Debug for CoordinationClock {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CoordinationClock")
            .field("time_basis_ref", &self.time_basis_ref)
            .field("live", &self.is_live())
            .finish_non_exhaustive()
    }
}

impl CoordinationClock {
    /// The node monotonic clock (nanosecond ticks since its own monotonic origin) under the
    /// admitted live lease-clock profile. Its basis ref binds that profile, the wall instant
    /// the origin was anchored at, and a process-local open sequence, so two live clocks never
    /// share a basis.
    pub fn live() -> crate::error::Result<Self> {
        let profile = crate::fabric_time::admit_profile(&super::rebasing::coordination_live_time_profile())?;
        let mut wall = crate::fabric_time::LiveClockAdapter::new(&profile.profile, 0)?;
        let anchor = wall.observe_wall()?;
        let open_sequence = LIVE_COORDINATION_CLOCK_OPENS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let live = LiveClock {
            origin: read_node_monotonic_instant(),
            profile_ref: profile.profile_ref,
            anchor_unix_nanos: anchor.unix_nanos,
            open_sequence,
        };
        Ok(Self {
            time_basis_ref: live.basis_ref(),
            source: ClockSource::Live(live),
        })
    }

    /// Test-only: binds an arbitrary timer adapter to a basis.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn new(
        time_basis_ref: impl Into<String>,
        adapter: Box<dyn crate::fabric_time::TimerClockAdapter + Send>,
    ) -> crate::error::Result<Self> {
        let time_basis_ref = time_basis_ref.into();
        super::validate_coordination_ref(&time_basis_ref, "coordination time basis ref")?;
        Ok(Self {
            time_basis_ref,
            source: ClockSource::Deterministic(adapter),
        })
    }

    /// Test-only deterministic clock reading `ticks` on the fixture basis; tests move time by
    /// installing a fixture clock with later ticks.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn fixture(ticks: u64) -> Self {
        Self::deterministic(molten_coordination_core::fixture::coordination_fixture_time_basis_ref(), ticks)
    }

    /// Test-only deterministic clock reading `ticks` on an explicit basis.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn fixture_on_basis(time_basis_ref: impl Into<String>, ticks: u64) -> crate::error::Result<Self> {
        let time_basis_ref = time_basis_ref.into();
        super::validate_coordination_ref(&time_basis_ref, "coordination time basis ref")?;
        Ok(Self::deterministic(time_basis_ref, ticks))
    }

    /// A deterministic clock frozen at `ticks`; outside tests only simulation runtimes hold one.
    pub(super) fn deterministic(time_basis_ref: String, ticks: u64) -> Self {
        Self {
            source: ClockSource::Deterministic(Box::new(FixtureClockAdapter {
                profile_ref: time_basis_ref.clone(),
                ticks,
            })),
            time_basis_ref,
        }
    }

    /// The frozen simulation clock of the deterministic coordination fixture.
    pub(super) fn simulation_fixture() -> Self {
        Self::deterministic(molten_coordination_core::fixture::coordination_fixture_time_basis_ref(), 0)
    }

    pub fn is_live(&self) -> bool {
        matches!(self.source, ClockSource::Live(_))
    }

    /// Verifies that this is a sealed live clock whose basis ref is the one its provenance commits
    /// to: the admitted lease-clock profile and the node monotonic origin it counts from.
    pub(super) fn verify_live_provenance(&self) -> crate::error::Result<()> {
        let ClockSource::Live(live) = &self.source else {
            return Err(crate::error::Failure::invalid_harness(
                "coordination accepts only a live node monotonic clock here; deterministic clocks belong to simulation runtimes",
            ));
        };
        let profile = crate::fabric_time::admit_profile(&super::rebasing::coordination_live_time_profile())?;
        if live.profile_ref != profile.profile_ref || live.basis_ref() != self.time_basis_ref {
            return Err(crate::error::Failure::invalid_harness(
                "coordination live clock provenance does not match its time basis",
            ));
        }
        Ok(())
    }
}

impl CoordinationClockPort for CoordinationClock {
    type Error = crate::error::Failure;

    fn time_basis_ref(&self) -> &str {
        &self.time_basis_ref
    }

    /// A port failure keeps its fabric failure class.
    fn sample(&mut self) -> crate::error::Result<molten_coordination_core::time::CoordinationTimeSample> {
        let ticks = match &mut self.source {
            ClockSource::Live(live) => live.ticks_at(read_node_monotonic_instant())?,
            ClockSource::Deterministic(adapter) => adapter.now_ticks()?,
        };
        Ok(molten_coordination_core::time::CoordinationTimeSample {
            time_basis_ref: self.time_basis_ref.clone(),
            ticks,
        })
    }
}

#[derive(Debug)]
pub(super) struct FixtureClockAdapter {
    pub(super) profile_ref: String,
    pub(super) ticks: u64,
}

impl crate::fabric_time::TimerClockAdapter for FixtureClockAdapter {
    fn profile_ref(&self) -> &str {
        &self.profile_ref
    }

    fn timer_domain(&self) -> crate::fabric_time::TimeDomain {
        crate::fabric_time::TimeDomain::Virtual
    }

    fn now_ticks(&mut self) -> crate::fabric::FabricPortResult<u64> {
        Ok(self.ticks)
    }

    fn await_ticks(&mut self, target_ticks: u64) -> crate::fabric::FabricPortResult<u64> {
        if target_ticks <= self.ticks {
            return Ok(self.ticks);
        }
        Err(crate::fabric::FabricPortError::malformed(format!(
            "coordination fixture clock at {} does not advance to {target_ticks} by waiting",
            self.ticks
        )))
    }
}
