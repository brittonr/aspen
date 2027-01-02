//! The shell-owned coordination clock: the sealed live node monotonic clock, and deterministic
//! clocks for simulation runtimes and test fixtures. It implements the kernel's
//! [`CoordinationClockPort`].

use molten_coordination_core::chronology::CoordinationClockPort;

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

#[octet::sealed_enum]
pub(super) enum ClockSource {
    Live(LiveClock),
    Deterministic(Box<dyn crate::fabric_time::TimerClockAdapter + Send>),
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// The coordination shell's [`CoordinationClockPort::Admission`]: the proof the kernel's runtime
/// constructor and clock basis transition require. Its field is private and only this shell
/// creates one, after its own admission checks, so no caller outside `coordination` can build a
/// runtime on, or move a runtime to, a clock or shared reading the shell did not admit. The public
/// routes stay [`super::new_coordination_runtime`], [`super::new_coordination_simulation_runtime`]
/// and [`super::recreate_coordination_live_clock`], whatever features are enabled.
///
/// Code outside the shell cannot mint a seal:
/// ```compile_fail,E0451
/// let _seal = molten::orchestration::CoordinationClockSeal { _sealed: () };
/// ```
/// so the kernel constructor cannot skip the live provenance check:
/// ```compile_fail,E0308
/// fn bypass(manifest: &molten_preserves_core::model::PackedValue, clock: molten::orchestration::CoordinationClock) {
///     let _ = molten_coordination_core::machine::ControlRuntime::build(manifest, manifest, clock, ());
/// }
/// ```
/// nor can a caller pick the clock or the shared reading of a basis transition:
/// ```compile_fail,E0308
/// use molten::orchestration::{CoordinationClock, CoordinationRuntime, ControlState};
/// use molten_coordination_core::regime::{AdmittedClock, commit_clock_transition};
/// use molten_coordination_core::chronology::SharedClockReading;
/// fn rebase(runtime: &mut CoordinationRuntime, clock: CoordinationClock, authority: &[String]) {
///     let reading = |_: &CoordinationClock, state: &ControlState, _: &CoordinationClock| {
///         molten::failures::Result::Ok(SharedClockReading { retiring_ticks: state.time_ticks, next_ticks: 0 })
///     };
///     let screen = molten::quorum::TextCommandScreen;
///     let next = AdmittedClock { clock, admission: () };
///     let _ = commit_clock_transition(runtime, next, authority, reading, &screen);
/// }
/// ```
/// and the kernel's test-only clock hook is not compiled into the library:
/// ```compile_fail,E0599
/// use molten::orchestration::{CoordinationClock, CoordinationRuntime};
/// fn freeze(runtime: &mut CoordinationRuntime, frozen: CoordinationClock) {
///     runtime.install_clock_for_test(frozen);
/// }
/// ```
#[derive(Debug)]
pub struct CoordinationClockSeal {
    _sealed: (),
}

impl CoordinationClockSeal {
    /// Issued only by this shell's constructors and clock basis transitions.
    pub(super) const fn admitted() -> Self {
        Self { _sealed: () }
    }
}

/// Sealed live clock: only [`CoordinationClock::live`] constructs one. Its ticks are nanoseconds
/// since its origin on the node monotonic source, so one reading of that source converts into every
/// live basis. It keeps the provenance its basis ref commits to: the admitted lease-clock profile,
/// the wall instant its origin was anchored at, and a process-local open sequence.
pub(super) struct LiveClock {
    adapter: crate::fabric_time::LiveClockAdapter,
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

    /// One reading of the node monotonic source through the fabric-time live clock adapter.
    pub(super) fn observe_instant(
        &self,
    ) -> crate::fabric::BoundaryResult<molten_node_host::host_clock::MonotonicInstant> {
        self.adapter
            .observe_monotonic_instant()
            .ok_or_else(|| crate::fabric::BoundaryError::malformed("node monotonic reading overflows Instant"))
    }

    /// This basis's ticks at one reading of the node monotonic source.
    pub(super) fn ticks_at(
        &self,
        instant: molten_node_host::host_clock::MonotonicInstant,
    ) -> crate::fabric::BoundaryResult<u64> {
        let elapsed = instant.checked_duration_since(self.adapter.monotonic_origin()).ok_or_else(|| {
            crate::fabric::BoundaryError::malformed("node monotonic reading precedes the coordination clock origin")
        })?;
        u64::try_from(elapsed.as_nanos())
            .map_err(|_| crate::fabric::BoundaryError::malformed("coordination clock ticks overflow u64 nanoseconds"))
    }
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
    pub fn live() -> crate::failures::Result<Self> {
        let profile = crate::fabric_time::admit_profile(&super::rebasing::coordination_live_time_profile())?;
        let mut adapter = crate::fabric_time::LiveClockAdapter::new(&profile.profile, 0)?;
        let anchor = adapter.observe_wall()?;
        let open_sequence = LIVE_COORDINATION_CLOCK_OPENS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let live = LiveClock {
            adapter,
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
    ) -> crate::failures::Result<Self> {
        let time_basis_ref = time_basis_ref.into();
        super::validate_coordination_ref(
            &time_basis_ref,
            molten_coordination_core::refcheck::FieldLabel("coordination time basis ref"),
        )?;
        Ok(Self {
            time_basis_ref,
            source: ClockSource::Deterministic(adapter),
        })
    }

    /// Test-only deterministic clock reading `ticks` on the fixture basis; tests move time by
    /// installing a fixture clock with later ticks.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn fixture(ticks: u64) -> Self {
        Self::deterministic(molten_coordination_core::scripted::control_fixture_time_basis_ref(), ticks)
    }

    /// Test-only deterministic clock reading `ticks` on an explicit basis.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn fixture_on_basis(time_basis_ref: impl Into<String>, ticks: u64) -> crate::failures::Result<Self> {
        let time_basis_ref = time_basis_ref.into();
        super::validate_coordination_ref(
            &time_basis_ref,
            molten_coordination_core::refcheck::FieldLabel("coordination time basis ref"),
        )?;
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
        Self::deterministic(molten_coordination_core::scripted::control_fixture_time_basis_ref(), 0)
    }

    pub fn is_live(&self) -> bool {
        matches!(self.source, ClockSource::Live(_))
    }

    /// Verifies that this is a sealed live clock whose basis ref is the one its provenance commits
    /// to: the admitted lease-clock profile and the node monotonic origin it counts from.
    pub(super) fn verify_live_provenance(&self) -> crate::failures::Result<()> {
        let ClockSource::Live(live) = &self.source else {
            return Err(crate::failures::Failure::invalid_harness(
                "coordination accepts only a live node monotonic clock here; deterministic clocks belong to simulation runtimes",
            ));
        };
        let profile = crate::fabric_time::admit_profile(&super::rebasing::coordination_live_time_profile())?;
        if live.profile_ref != profile.profile_ref || live.basis_ref() != self.time_basis_ref {
            return Err(crate::failures::Failure::invalid_harness(
                "coordination live clock provenance does not match its time basis",
            ));
        }
        Ok(())
    }
}

impl CoordinationClockPort for CoordinationClock {
    type Admission = CoordinationClockSeal;
    type Error = crate::failures::Failure;

    fn time_basis_ref(&self) -> &str {
        &self.time_basis_ref
    }

    /// A port failure keeps its fabric failure class.
    fn sample(&mut self) -> crate::failures::Result<molten_coordination_core::chronology::ControlTimeSample> {
        let ticks = match &mut self.source {
            ClockSource::Live(live) => crate::fabric_time::TimerClockAdapter::now_ticks(&mut live.adapter)?,
            ClockSource::Deterministic(adapter) => adapter.now_ticks()?,
        };
        Ok(molten_coordination_core::chronology::ControlTimeSample {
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

    fn now_ticks(&mut self) -> crate::fabric::BoundaryResult<u64> {
        Ok(self.ticks)
    }

    fn await_ticks(&mut self, target_ticks: u64) -> crate::fabric::BoundaryResult<u64> {
        if target_ticks <= self.ticks {
            return Ok(self.ticks);
        }
        Err(crate::fabric::BoundaryError::malformed(format!(
            "coordination fixture clock at {} does not advance to {target_ticks} by waiting",
            self.ticks
        )))
    }
}
