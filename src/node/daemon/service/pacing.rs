//! Paced idle waits between control-service ticks behind an injectable monotonic clock port.

/// Poll period of an idle wait: pending work or the stop marker is noticed within this bound.
pub(in super::super) const POLL_MS: u64 = 100;

/// Polls one wait may take: every interval fits, plus the first and last partial poll.
const MAX_WAIT_POLLS: u64 = super::super::vocabulary::settings::MAX_CONTROL_SERVICE_TICK_INTERVAL_MS / POLL_MS + 2;

const WAIT_CLOCK_PROFILE_ID: &str = "molten.node.control-service-wait";
const NANOS_PER_MILLISECOND: u64 = 1_000_000;
/// The wait clock arms no deadline longer than the largest tick interval.
const WAIT_CLOCK_MAX_TICKS: u64 =
    super::super::vocabulary::settings::MAX_CONTROL_SERVICE_TICK_INTERVAL_MS * NANOS_PER_MILLISECOND;
/// The wait clock admits no timers, runnables, entropy draws or scheduler work of its own.
const WAIT_CLOCK_UNIT_BOUND: u64 = 1;

/// Monotonic milliseconds and sleeping for paced control-service ticks. Production reads the
/// fabric-time live monotonic clock; tests inject a clock that advances only when it sleeps.
pub(in super::super) trait ServiceWaitPort {
    fn now_ms(&self) -> u64;
    fn sleep_ms(&self, ms: u64);
}

/// The live wait port over an admitted fabric-time monotonic clock.
pub(in super::super) struct LiveServiceWait {
    clock: std::cell::RefCell<crate::fabric_time::LiveClockAdapter>,
}

impl LiveServiceWait {
    pub(in super::super) fn open() -> crate::failures::Result<Self> {
        let profile = crate::fabric_time::admit_profile(&crate::fabric_time::TimeProfileDescriptor {
            schema: crate::fabric_time::FABRIC_TIME_PROFILE_SCHEMA.to_string(),
            profile_id: WAIT_CLOCK_PROFILE_ID.to_string(),
            profile_ref: crate::codec::content_ref_from_bytes(WAIT_CLOCK_PROFILE_ID.as_bytes()),
            kind: crate::fabric_time::TimeProfileKind::Live,
            supported_domains: crate::fabric_time::REQUIRED_TIME_DOMAINS.to_vec(),
            max_span_ticks: WAIT_CLOCK_MAX_TICKS,
            max_uncertainty_ticks: WAIT_CLOCK_UNIT_BOUND,
            max_timers: WAIT_CLOCK_UNIT_BOUND,
            max_runnables: WAIT_CLOCK_UNIT_BOUND,
            max_entropy_request_bytes: WAIT_CLOCK_UNIT_BOUND,
            max_entropy_total_bytes: WAIT_CLOCK_UNIT_BOUND,
            max_scheduler_concurrency: WAIT_CLOCK_UNIT_BOUND,
            max_scheduler_queue_depth: WAIT_CLOCK_UNIT_BOUND,
            fairness_bound_turns: None,
            scheduler_policy: crate::fabric_time::SchedulerPolicy {
                ordering: crate::fabric_time::SchedulerOrdering::PriorityThenFifo,
                replay: crate::fabric_time::SchedulerReplayPolicy::RecordedChoiceRequired,
                overload: crate::fabric_time::SchedulerOverloadPolicy::Reject,
            },
            evidence_mode: crate::fabric_time::TimeEvidenceMode::SelectedSemanticBoundaries,
            non_claims: crate::fabric_time::REQUIRED_TIME_NON_CLAIMS.to_vec(),
        })?;
        debug_assert!(!profile.profile.profile_id.is_empty());
        debug_assert_eq!(profile.profile.kind, crate::fabric_time::TimeProfileKind::Live);
        Ok(Self {
            clock: std::cell::RefCell::new(crate::fabric_time::LiveClockAdapter::new(&profile.profile, 0)?),
        })
    }
}

impl ServiceWaitPort for LiveServiceWait {
    fn now_ms(&self) -> u64 {
        // An unreadable clock ends the wait at once rather than stalling the service.
        self.clock
            .borrow_mut()
            .observe_monotonic()
            .map_or(u64::MAX, |instant| instant.ticks / NANOS_PER_MILLISECOND)
    }

    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// Why an idle wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum WaitEnd {
    Deadline,
    Work,
    Stop,
}

/// Waits until `deadline_ms`, polling every [`POLL_MS`] for the stop marker, a pending ingress
/// envelope or a pending control request, and returns early on any of them. Envelopes in
/// `undelivered` failed delivery on the last tick and do not count as new work.
// r[impl molten.node.control_service_pacing]
pub(in super::super) fn wait_for_work(
    input: &super::super::ops::serving::ServiceTickInput<'_>,
    deadline_ms: u64,
    undelivered: &[String],
) -> crate::failures::Result<WaitEnd> {
    for _ in 0..MAX_WAIT_POLLS {
        if stop_marker_present(input)? {
            return Ok(WaitEnd::Stop);
        }
        if super::super::ops::ticking::has_pending_service_work(input.state_root, input.topic, undelivered)? {
            return Ok(WaitEnd::Work);
        }
        let remaining_ms = deadline_ms.saturating_sub(input.wait.now_ms());
        if remaining_ms == 0 {
            return Ok(WaitEnd::Deadline);
        }
        input.wait.sleep_ms(remaining_ms.min(POLL_MS));
    }
    Ok(WaitEnd::Deadline)
}

pub(in super::super) fn stop_marker_present(
    input: &super::super::ops::serving::ServiceTickInput<'_>,
) -> crate::failures::Result<bool> {
    marker_present(input.state_root, input.stop_marker)
}

fn marker_present(
    state_root: &crate::node_state::DirectoryRoot,
    stop_marker: Option<&crate::node_state::RelativePath>,
) -> crate::failures::Result<bool> {
    match stop_marker {
        Some(marker) => state_root.try_exists(marker),
        None => Ok(false),
    }
}

/// Waits until `deadline_ms`, polling every [`POLL_MS`] for the stop marker alone, after a run
/// that ended before its tick budget without doing work and not at the stop marker. Pending work
/// does not end this wait: the run could not serve it, and waking for it would start the next such
/// run at once. A marker that cannot be read counts as absent, so the run is still held to its
/// interval.
// r[impl molten.node.control_service_denied_run_pacing]
pub(in super::super) fn wait_for_stop(
    state_root: &crate::node_state::DirectoryRoot,
    stop_marker: Option<&crate::node_state::RelativePath>,
    wait: &dyn ServiceWaitPort,
    deadline_ms: u64,
) {
    for _ in 0..MAX_WAIT_POLLS {
        if marker_present(state_root, stop_marker).unwrap_or(false) {
            return;
        }
        let remaining_ms = deadline_ms.saturating_sub(wait.now_ms());
        if remaining_ms == 0 {
            return;
        }
        wait.sleep_ms(remaining_ms.min(POLL_MS));
    }
}
