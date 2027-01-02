//! Continuous event-driven long-running daemon mode owning one shared [`ContinuousDaemonRouter`].
//!
//! Runs past legacy `--max-ticks` bounds until an explicit shutdown signal, stop marker, or control
//! `shutdown` request arrives, with zero steady-state idle disk writes (`0 B/s <= 0.5 KiB/s`).
//! Legacy bounded `--max-ticks` serving in `serving.rs` / `ticking.rs` remains completely
//! untouched.

// r[impl molten.node_runtime.event_driven_daemon_and_wal_recovery]

#[path = "continuous/driver.rs"]
mod driver;

/// Inputs for starting the continuous event-driven `molten node serve` daemon.
pub struct ContinuousServeInput<'a> {
    pub state_root: &'a std::path::Path,
    pub topic: &'a str,
    /// Paced liveness check interval (`1..=60000` ms) when idle.
    pub liveness_interval_ms: u64,
    pub max_requests_per_tick: u64,
    pub supervisor_policy_value: Option<&'a preserves::IOValue>,
    pub stop_marker: Option<&'a str>,
    pub bind_addr: Option<std::net::SocketAddr>,
    pub router_config: super::super::listen::mux::ContinuousRouterConfig,
}

/// Summary of one continuous event-driven daemon run upon clean shutdown or denial.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContinuousServeOutcome {
    pub decision: String,
    pub service_lock_ref: Option<String>,
    pub bound_endpoint_id: String,
    pub mounted_alpns: Vec<Vec<u8>>,
    pub gossip_plaintext_peer_data_suppressed: bool,
    pub liveness_cycles: u64,
    pub active_work_turns: u64,
    pub idle_cycles: u64,
    pub ingress_receipt_refs: Vec<String>,
    pub processed_request_refs: Vec<String>,
    pub has_stopped: bool,
    pub diagnostics: Vec<String>,
}

/// Starts continuous event-driven daemon mode over one shared native `iroh::protocol::Router`.
// r[impl molten.node_runtime.event_driven_daemon_and_wal_recovery]
pub async fn serve_control_live_continuous<F>(
    input: ContinuousServeInput<'_>,
    work_notify: std::sync::Arc<tokio::sync::Notify>,
    shutdown: F,
) -> crate::failures::Result<ContinuousServeOutcome>
where
    F: std::future::Future<Output = ()>,
{
    super::super::store::storage::validate_state_root(input.state_root)?;
    let state_root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    serve_control_live_continuous_with_root(&state_root, input, work_notify, shutdown).await
}

/// Capability-rooted continuous event-driven daemon loop.
pub async fn serve_control_live_continuous_with_root<F>(
    state_root: &crate::node_state::DirectoryRoot,
    input: ContinuousServeInput<'_>,
    work_notify: std::sync::Arc<tokio::sync::Notify>,
    shutdown: F,
) -> crate::failures::Result<ContinuousServeOutcome>
where
    F: std::future::Future<Output = ()>,
{
    let params = driver::ContinuousStartParams {
        topic: input.topic,
        liveness_interval_ms: input.liveness_interval_ms,
        max_requests_per_tick: input.max_requests_per_tick,
        stop_marker: input.stop_marker,
    };
    let _stop_marker = driver::validate_continuous_start(state_root, &params)?;
    let supervisor_policy = input
        .supervisor_policy_value
        .map(|value| {
            super::super::lifecycle::supervision::import_control_supervisor_policy_with_root(state_root, value)
        })
        .transpose()?;
    let startup = super::super::store::leases::current_startup_receipt(state_root)?;

    let lock_input = driver::lock_bridge_input(&input);
    let existing_lock = super::super::ops::restarts::handle_existing_service_lock(
        state_root,
        &lock_input,
        &startup,
        supervisor_policy.as_ref(),
        Vec::new(),
    )?;
    if let Some(denied) = existing_lock.denied {
        return Ok(driver::denied_continuous_outcome(denied.decision, denied.service_lock_ref));
    }

    let router = super::super::listen::mux::ContinuousDaemonRouter::bind_with_root(
        state_root,
        input.bind_addr,
        input.router_config,
    )
    .await?;
    let snapshot = driver::RouterSnapshot {
        bound_endpoint_id: router.bound_endpoint_id().to_owned(),
        mounted_alpns: router.mounted_alpns().to_vec(),
        is_gossip_suppressed: router.gossip_plaintext_peer_data_suppressed(),
    };
    let start = super::super::ops::restarts::start_service_run(
        state_root,
        &lock_input,
        &startup,
        supervisor_policy.as_ref(),
        existing_lock.supervisor_receipt_refs,
    )?;

    let state = driver::run_event_loop(state_root, &params, &work_notify, shutdown).await?;
    router.shutdown().await?;
    debug_assert!(!start.service_lock_ref.is_empty());
    debug_assert!(snapshot.bound_endpoint_id.starts_with("iroh:"));
    debug_assert!(!start.service_lock_ref.is_empty());
    debug_assert!(state.has_stopped || !state.diagnostics.is_empty());
    driver::finish_continuous_run(state_root, start.service_lock_ref, snapshot, state)
}

#[cfg(test)]
pub(in super::super) struct PacedLoopConfig<'a> {
    pub(in super::super) topic: &'a str,
    pub(in super::super) liveness_interval_ms: u64,
    pub(in super::super) max_requests_per_tick: u64,
    pub(in super::super) stop_marker: Option<&'a str>,
}

/// Deterministic paced continuous loop using an injectable [`ServiceWaitPort`] for low-I/O and
/// unbounded-cycle verification without sleeping real wall-clock time.
#[cfg(test)]
pub(in super::super) fn serve_continuous_with_wait(
    state_root: &crate::node_state::DirectoryRoot,
    config: &PacedLoopConfig<'_>,
    wait: &dyn super::super::ops::pacing::ServiceWaitPort,
) -> crate::failures::Result<ContinuousServeOutcome> {
    let params = driver::ContinuousStartParams {
        topic: config.topic,
        liveness_interval_ms: config.liveness_interval_ms,
        max_requests_per_tick: config.max_requests_per_tick,
        stop_marker: config.stop_marker,
    };
    let stop_marker_path = driver::validate_continuous_start(state_root, &params)?;
    let startup = super::super::store::leases::current_startup_receipt(state_root)?;
    let lock_input = super::super::vocabulary::requests::ControlServeInput {
        state_root: std::path::Path::new("continuous"),
        topic: config.topic,
        max_ticks: 1,
        tick_interval_ms: config.liveness_interval_ms,
        max_requests_per_tick: config.max_requests_per_tick,
        supervisor_policy_value: None,
        stop_marker: config.stop_marker,
    };
    let start = super::super::ops::restarts::start_service_run(state_root, &lock_input, &startup, None, Vec::new())?;

    let mut state = driver::ContinuousLoopState::default();
    loop {
        if config.stop_marker.is_some() && driver::stop_marker_exists(state_root, stop_marker_path.as_ref())? {
            state.has_stopped = true;
            state.diagnostics.push(super::super::ops::ticking::STOP_MARKER_OBSERVED.to_owned());
            break;
        }
        if driver::run_continuous_turn(state_root, config.topic, config.max_requests_per_tick, &mut state)? {
            break;
        }
        wait.sleep_ms(config.liveness_interval_ms);
    }

    debug_assert!(!start.service_lock_ref.is_empty());
    debug_assert!(state.has_stopped || !state.diagnostics.is_empty());
    driver::finish_continuous_run(
        state_root,
        start.service_lock_ref,
        driver::RouterSnapshot {
            bound_endpoint_id: String::new(),
            mounted_alpns: Vec::new(),
            is_gossip_suppressed: true,
        },
        state,
    )
}
