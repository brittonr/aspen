//! Live coordination clock transitions: the admitted lease-clock profile, the single shared reading
//! of the node monotonic source, and the node capability that recreates a runtime's live clock.

const COORDINATION_LIVE_TIME_PROFILE_ID: &str = "molten.coordination.lease-clock";
/// The lease clock admits one monotonic reading at a time and no timers, runnables, or entropy of
/// its own.
const COORDINATION_LIVE_TIME_UNIT_BOUND: u64 = 1;

pub(super) fn coordination_live_time_profile() -> crate::fabric_time::TimeProfileDescriptor {
    crate::fabric_time::TimeProfileDescriptor {
        schema: crate::fabric_time::FABRIC_TIME_PROFILE_SCHEMA.to_string(),
        profile_id: COORDINATION_LIVE_TIME_PROFILE_ID.to_string(),
        profile_ref: molten_preserves_core::build::content_ref_from_bytes(COORDINATION_LIVE_TIME_PROFILE_ID.as_bytes()),
        kind: crate::fabric_time::TimeProfileKind::Live,
        supported_domains: crate::fabric_time::REQUIRED_TIME_DOMAINS.to_vec(),
        max_duration_ticks: molten_coordination_core::vocab::MAX_COORDINATION_LEASE_TICKS,
        max_uncertainty_ticks: COORDINATION_LIVE_TIME_UNIT_BOUND,
        max_timers: COORDINATION_LIVE_TIME_UNIT_BOUND,
        max_runnables: COORDINATION_LIVE_TIME_UNIT_BOUND,
        max_entropy_request_bytes: COORDINATION_LIVE_TIME_UNIT_BOUND,
        max_entropy_total_bytes: COORDINATION_LIVE_TIME_UNIT_BOUND,
        max_scheduler_concurrency: COORDINATION_LIVE_TIME_UNIT_BOUND,
        max_scheduler_queue_depth: COORDINATION_LIVE_TIME_UNIT_BOUND,
        fairness_bound_turns: None,
        scheduler_policy: crate::fabric_time::SchedulerPolicy {
            ordering: crate::fabric_time::SchedulerOrdering::PriorityThenFifo,
            replay: crate::fabric_time::SchedulerReplayPolicy::RecordedChoiceRequired,
            overload: crate::fabric_time::SchedulerOverloadPolicy::Reject,
        },
        evidence_mode: crate::fabric_time::TimeEvidenceMode::SelectedSemanticBoundaries,
        non_claims: crate::fabric_time::REQUIRED_TIME_NON_CLAIMS.to_vec(),
    }
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// Node capability, not a request operation: the node shell recreates the runtime's live
/// coordination clock (for example after the monotonic clock source is reopened) and commits the
/// basis change. No coordination request, payload, or CLI command reaches it. The caller supplies
/// no clock: the runtime opens a fresh sealed live clock itself, so no frozen or arbitrary clock
/// can be installed.
///
/// Leases are re-anchored with their remaining TTL, translated through one shared reading of the
/// node monotonic source: every check runs first, then a single instant is converted into both the
/// retiring and the new basis, and each lease's new expiry is `new_now + (old_expiry - old_now)`,
/// saturating at zero. No time is lost between the two readings, so an expired lease stays expired
/// and repeated recreations, whatever authority ref accompanies them, never extend a lease. Fencing
/// state is preserved. The committed transition record carries both readings, so replaying it
/// reproduces the re-anchored state.
pub fn recreate_coordination_live_clock(
    runtime: &mut super::CoordinationRuntime,
    authority_refs: &[String],
) -> crate::failures::Result<molten_coordination_core::regime::CoordinationClockTransition> {
    transition_coordination_clock(runtime, super::pacing::CoordinationClock::live()?, authority_refs)
}

/// Installs an admitted live clock: it must be a sealed live clock whose basis ref matches its
/// provenance, and the runtime's current clock must be live. Simulation runtimes keep their
/// deterministic clock.
pub(super) fn transition_coordination_clock(
    runtime: &mut super::CoordinationRuntime,
    clock: super::pacing::CoordinationClock,
    authority_refs: &[String],
) -> crate::failures::Result<molten_coordination_core::regime::CoordinationClockTransition> {
    clock.verify_live_provenance()?;
    if !runtime.clock().is_live() {
        return Err(crate::failures::Failure::invalid_harness(
            "coordination simulation runtimes keep their deterministic clock; only live runtimes change clock basis",
        ));
    }
    commit_clock_transition(runtime, clock, authority_refs, live_shared_reading)
}

/// Converts one node monotonic reading into both live bases. If the retiring clock no longer reads
/// on the committed basis (as after a restart), the retiring side is credited only up to the last
/// committed sample. That conservative gap can keep a lease live for the unobserved time between
/// that sample and the restart, but it never expires a lease early.
pub(super) fn live_shared_reading(
    retiring: &super::pacing::CoordinationClock,
    state: &molten_coordination_core::committed::CoordinationState,
    next: &super::pacing::CoordinationClock,
) -> crate::failures::Result<molten_coordination_core::chronology::SharedClockReading> {
    let super::pacing::ClockSource::Live(next_live) = &next.source else {
        return Err(crate::failures::Failure::invalid_harness(
            "coordination clock transitions translate only between live clocks",
        ));
    };
    let instant = super::pacing::read_node_monotonic_instant();
    let next_ticks = next_live.ticks_at(instant)?;
    let retiring_ticks = match &retiring.source {
        super::pacing::ClockSource::Live(live) if retiring.time_basis_ref == state.time_basis_ref => {
            live.ticks_at(instant)?
        }
        _ => state.time_ticks,
    };
    Ok(molten_coordination_core::chronology::SharedClockReading {
        retiring_ticks,
        next_ticks,
    })
}

/// Commits a clock basis transition whose clock and shared reading this shell has already
/// admitted, through the kernel, which takes the shell's seal as proof. All checks run before
/// `read_shared` takes the single reading that both bases are translated through.
pub(super) fn commit_clock_transition(
    runtime: &mut super::CoordinationRuntime,
    clock: super::pacing::CoordinationClock,
    authority_refs: &[String],
    read_shared: impl FnOnce(
        &super::pacing::CoordinationClock,
        &molten_coordination_core::committed::CoordinationState,
        &super::pacing::CoordinationClock,
    ) -> crate::failures::Result<molten_coordination_core::chronology::SharedClockReading>,
) -> crate::failures::Result<molten_coordination_core::regime::CoordinationClockTransition> {
    let screen = crate::quorum::TextCommandScreen;
    let next = molten_coordination_core::regime::AdmittedClock {
        clock,
        admission: super::pacing::CoordinationClockSeal::admitted(),
    };
    molten_coordination_core::regime::commit_clock_transition(runtime, next, authority_refs, read_shared, &screen)
        .map_err(super::facade::runtime_failure)
}
