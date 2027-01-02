//! Control service entry and service-run working records.

pub fn serve_control(
    input: &super::super::vocabulary::requests::ControlServeInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlServe> {
    admit_pacing(input)?;
    serve_control_with_wait(input, &super::super::ops::pacing::LiveServiceWait::open()?)
}

/// Serves one local run, then holds a run that returned its receipt early and idle (see
/// `ended_early_idle`) until one tick interval after it began, so a caller that loops serve runs
/// never restarts it at once. The stop marker ends the hold within one poll. A run that returns an
/// error is not held.
// r[impl molten.node.control_service_denied_run_pacing]
pub(in super::super) fn serve_control_with_wait(
    input: &super::super::vocabulary::requests::ControlServeInput<'_>,
    wait: &dyn super::super::ops::pacing::ServiceWaitPort,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlServe> {
    let stop_marker = admit_pacing(input)?;
    let started_ms = wait.now_ms();
    let state_root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    super::super::store::storage::validate_state_root(input.state_root)?;
    let served = serve_control_with_root(&state_root, input, wait)?;
    if ended_early_idle(&served, input.max_ticks) {
        let deadline_ms = started_ms.saturating_add(input.tick_interval_ms);
        super::super::ops::pacing::wait_for_stop(&state_root, stop_marker.as_ref(), wait, deadline_ms);
    }
    Ok(served)
}

/// Whether a run ended before its tick budget, not at the stop marker or a shutdown, having
/// delivered no ingress and processed no request: a service-lock or restart-bound denial before any
/// tick, a failed stop-marker scan, or an ingress scan or control loop that failed on a tick.
fn ended_early_idle(served: &super::super::vocabulary::outcomes::ControlServe, max_ticks: u64) -> bool {
    let has_done_work = !served.ingress_receipt_refs.is_empty() || !served.processed_request_refs.is_empty();
    let has_run_out = served.has_stopped || served.ticks >= max_ticks;
    !(has_done_work || has_run_out)
}

/// Refuses an out-of-range tick interval or a malformed stop marker before any effect.
// r[impl molten.node.control_service_pacing]
pub(in super::super) fn admit_pacing(
    input: &super::super::vocabulary::requests::ControlServeInput<'_>,
) -> crate::failures::Result<Option<crate::node_state::RelativePath>> {
    super::super::records::guards::validate_service_tick_interval(input.tick_interval_ms)?;
    input.stop_marker.map(crate::node_state::RelativePath::parse).transpose()
}

fn prepare_service_start(
    state_root: &crate::node_state::DirectoryRoot,
    input: &super::super::vocabulary::requests::ControlServeInput<'_>,
) -> crate::failures::Result<(
    Option<super::super::vocabulary::outcomes::ControlSupervisorPolicy>,
    crate::kernel::NodeStartupReceipt,
)> {
    admit_pacing(input)?;
    super::super::store::storage::validate_node_id(input.topic)?;
    super::super::store::storage::ensure_state_layout(state_root)?;
    super::super::records::guards::validate_service_tick_limit(input.max_ticks)?;
    super::super::records::guards::validate_loop_request_limit(input.max_requests_per_tick)?;
    let supervisor_policy = input
        .supervisor_policy_value
        .map(|value| {
            super::super::lifecycle::supervision::import_control_supervisor_policy_with_root(state_root, value)
        })
        .transpose()?;
    super::super::store::leases::require_active_lock(state_root)?;
    let startup = super::super::store::leases::current_startup_receipt(state_root)?;
    Ok((supervisor_policy, startup))
}

/// Serves one run without holding a run that ended early and idle; the live listener's single
/// drain tick calls it directly.
pub(in super::super) fn serve_control_with_root(
    state_root: &crate::node_state::DirectoryRoot,
    input: &super::super::vocabulary::requests::ControlServeInput<'_>,
    wait: &dyn super::super::ops::pacing::ServiceWaitPort,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlServe> {
    let (supervisor_policy, startup) = prepare_service_start(state_root, input)?;

    let existing_lock = super::super::ops::restarts::handle_existing_service_lock(
        state_root,
        input,
        &startup,
        supervisor_policy.as_ref(),
        Vec::new(),
    )?;
    if let Some(denied) = existing_lock.denied {
        return Ok(denied);
    }
    if let Some(denied) = exhausted_restart_denial(
        state_root,
        input,
        &startup,
        supervisor_policy.as_ref(),
        &existing_lock.supervisor_receipt_refs,
    )? {
        return Ok(denied);
    }

    let start = super::super::ops::restarts::start_service_run(
        state_root,
        input,
        &startup,
        supervisor_policy.as_ref(),
        existing_lock.supervisor_receipt_refs,
    )?;
    let run = tick_service_run(
        state_root,
        input,
        ServiceRunRefs {
            startup_receipt_ref: &startup.receipt_ref,
            service_lock_ref: &start.service_lock_ref,
        },
        wait,
    )?;
    let shutdown = super::super::ops::draining::note_shutdown_drain(ShutdownDrainInput {
        state_root,
        topic: input.topic,
        startup_receipt_ref: &startup.receipt_ref,
        service_lock_ref: &start.service_lock_ref,
        policy: supervisor_policy.as_ref(),
        run,
        supervisor_receipt_refs: start.supervisor_receipt_refs,
    })?;
    super::super::ops::draining::remove_service_lock(state_root, &start.service_lock_ref)?;
    debug_assert!(!start.service_lock_ref.is_empty());
    debug_assert!(!startup.receipt_ref.is_empty());
    super::super::ops::draining::finish_service_run(FinishServiceInput {
        state_root,
        topic: input.topic,
        max_ticks: input.max_ticks,
        tick_interval_ms: input.tick_interval_ms,
        max_requests_per_tick: input.max_requests_per_tick,
        startup_receipt_ref: &startup.receipt_ref,
        service_lock_ref: &start.service_lock_ref,
        supervisor_policy_ref: supervisor_policy.as_ref().map(|policy| policy.policy_ref.as_str()),
        supervisor_receipt_refs: shutdown.supervisor_receipt_refs,
        run: shutdown.run,
    })
}

struct ServiceRunRefs<'a> {
    startup_receipt_ref: &'a str,
    service_lock_ref: &'a str,
}

fn tick_service_run(
    state_root: &crate::node_state::DirectoryRoot,
    input: &super::super::vocabulary::requests::ControlServeInput<'_>,
    refs: ServiceRunRefs<'_>,
    wait: &dyn super::super::ops::pacing::ServiceWaitPort,
) -> crate::failures::Result<ServiceRunParts> {
    let stop_marker = admit_pacing(input)?;
    let max_ticks = super::super::records::guards::validate_service_tick_limit(input.max_ticks)?;
    let max_requests_per_tick =
        super::super::records::guards::validate_loop_request_limit(input.max_requests_per_tick)?;
    super::super::ops::ticking::run_service_ticks(ServiceTickInput {
        state_root,
        topic: input.topic,
        max_ticks: input.max_ticks,
        tick_interval_ms: input.tick_interval_ms,
        max_requests_per_tick: input.max_requests_per_tick,
        tick_cap: max_ticks,
        event_cap: max_ticks.saturating_mul(max_requests_per_tick),
        startup_receipt_ref: refs.startup_receipt_ref,
        service_lock_ref: refs.service_lock_ref,
        stop_marker: stop_marker.as_ref(),
        wait,
    })
}

fn exhausted_restart_denial(
    state_root: &crate::node_state::DirectoryRoot,
    input: &super::super::vocabulary::requests::ControlServeInput<'_>,
    startup: &crate::kernel::NodeStartupReceipt,
    supervisor_policy: Option<&super::super::vocabulary::outcomes::ControlSupervisorPolicy>,
    inherited_supervisor_receipt_refs: &[String],
) -> crate::failures::Result<Option<super::super::vocabulary::outcomes::ControlServe>> {
    let Some(policy) = supervisor_policy else {
        return Ok(None);
    };
    let prior_runs =
        super::super::lifecycle::supervision::count_prior_supervised_service_runs(state_root, &policy.policy_ref)?;
    if prior_runs > policy.max_restarts {
        return super::super::ops::restarts::denied_restart_attempt(
            state_root,
            input,
            super::super::ops::restarts::RestartDenialInput {
                startup,
                policy,
                prior_runs,
                inherited_supervisor_receipt_refs,
            },
        )
        .map(Some);
    }
    debug_assert!(prior_runs <= policy.max_restarts);
    debug_assert!(!policy.policy_ref.is_empty());
    Ok(None)
}

pub(in super::super) struct ExistingServiceLock {
    pub(in super::super) supervisor_receipt_refs: Vec<String>,
    pub(in super::super) denied: Option<super::super::vocabulary::outcomes::ControlServe>,
}

pub(in super::super) struct ServiceStart {
    pub(in super::super) service_lock_ref: String,
    pub(in super::super) supervisor_receipt_refs: Vec<String>,
}

pub(in super::super) struct ServiceTickInput<'a> {
    pub(in super::super) state_root: &'a crate::node_state::DirectoryRoot,
    pub(in super::super) topic: &'a str,
    pub(in super::super) max_ticks: u64,
    pub(in super::super) tick_interval_ms: u64,
    pub(in super::super) max_requests_per_tick: u64,
    pub(in super::super) tick_cap: usize,
    pub(in super::super) event_cap: usize,
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) service_lock_ref: &'a str,
    pub(in super::super) stop_marker: Option<&'a crate::node_state::RelativePath>,
    pub(in super::super) wait: &'a dyn super::super::ops::pacing::ServiceWaitPort,
}

pub(in super::super) struct ServiceRunParts {
    pub(in super::super) heartbeat_receipt_refs: Vec<String>,
    pub(in super::super) ingress_receipt_refs: Vec<String>,
    pub(in super::super) loop_receipt_refs: Vec<String>,
    pub(in super::super) processed_request_refs: Vec<String>,
    pub(in super::super) diagnostics: Vec<String>,
    pub(in super::super) ticks: u64,
    pub(in super::super) has_stopped: bool,
    /// Envelopes whose delivery failed on the most recent tick.
    pub(in super::super) undelivered_ingress_refs: Vec<String>,
}

pub(in super::super) struct ShutdownDrainInput<'a> {
    pub(in super::super) state_root: &'a crate::node_state::DirectoryRoot,
    pub(in super::super) topic: &'a str,
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) service_lock_ref: &'a str,
    pub(in super::super) policy: Option<&'a super::super::vocabulary::outcomes::ControlSupervisorPolicy>,
    pub(in super::super) run: ServiceRunParts,
    pub(in super::super) supervisor_receipt_refs: Vec<String>,
}

pub(in super::super) struct ShutdownDrain {
    pub(in super::super) run: ServiceRunParts,
    pub(in super::super) supervisor_receipt_refs: Vec<String>,
}

pub(in super::super) struct FinishServiceInput<'a> {
    pub(in super::super) state_root: &'a crate::node_state::DirectoryRoot,
    pub(in super::super) topic: &'a str,
    pub(in super::super) max_ticks: u64,
    pub(in super::super) tick_interval_ms: u64,
    pub(in super::super) max_requests_per_tick: u64,
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) service_lock_ref: &'a str,
    pub(in super::super) supervisor_policy_ref: Option<&'a str>,
    pub(in super::super) supervisor_receipt_refs: Vec<String>,
    pub(in super::super) run: ServiceRunParts,
}
