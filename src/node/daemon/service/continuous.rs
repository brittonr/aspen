//! Continuous event-driven long-running daemon mode owning one shared [`ContinuousDaemonRouter`].
//!
//! Runs past legacy `--max-ticks` bounds until an explicit shutdown signal, stop marker, or control
//! `shutdown` request arrives, with zero steady-state idle disk writes (`0 B/s <= 0.5 KiB/s`).
//! Legacy bounded `--max-ticks` serving in `serving.rs` / `ticking.rs` remains completely
//! untouched.

// r[impl molten.node_runtime.event_driven_daemon_and_wal_recovery]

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
    pub router_config: super::super::listen::router::ContinuousRouterConfig,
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
    super::super::state::storage::validate_state_root(input.state_root)?;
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
    let stop_marker = validate_continuous_start(
        state_root,
        input.topic,
        input.liveness_interval_ms,
        input.max_requests_per_tick,
        input.stop_marker,
    )?;
    let supervisor_policy = input
        .supervisor_policy_value
        .map(|value| {
            super::super::lifecycle::supervision::import_control_supervisor_policy_with_root(state_root, value)
        })
        .transpose()?;
    let startup = super::super::state::leases::current_startup_receipt(state_root)?;

    let lock_input = lock_bridge_input(&input);
    let existing_lock = super::super::service::restarts::handle_existing_service_lock(
        state_root,
        &lock_input,
        &startup,
        supervisor_policy.as_ref(),
        Vec::new(),
    )?;
    if let Some(denied) = existing_lock.denied {
        return Ok(denied_continuous_outcome(denied.decision, denied.service_lock_ref));
    }

    let router = super::super::listen::router::ContinuousDaemonRouter::bind_with_root(
        state_root,
        input.bind_addr,
        input.router_config,
    )
    .await?;
    let bound_endpoint_id = router.bound_endpoint_id().to_owned();
    let mounted_alpns = router.mounted_alpns().to_vec();
    let is_gossip_suppressed = router.gossip_plaintext_peer_data_suppressed();

    let start = super::super::service::restarts::start_service_run(
        state_root,
        &lock_input,
        &startup,
        supervisor_policy.as_ref(),
        existing_lock.supervisor_receipt_refs,
    )?;

    let mut state = ContinuousLoopState::default();
    let interval = std::time::Duration::from_millis(input.liveness_interval_ms);
    tokio::pin!(shutdown);

    loop {
        if stop_marker_exists(state_root, stop_marker.as_ref())? {
            state.has_stopped = true;
            state.diagnostics.push(super::super::service::ticking::STOP_MARKER_OBSERVED.to_owned());
            break;
        }
        if run_continuous_turn(state_root, input.topic, input.max_requests_per_tick, &mut state)? {
            break;
        }
        tokio::select! {
            biased;
            () = &mut shutdown => {
                state.has_stopped = true;
                break;
            }
            () = work_notify.notified() => {}
            () = tokio::time::sleep(interval) => {}
        }
    }

    router.shutdown().await?;
    finish_continuous_run(
        state_root,
        start.service_lock_ref,
        RouterSnapshot {
            bound_endpoint_id,
            mounted_alpns,
            is_gossip_suppressed,
        },
        state,
    )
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
    wait: &dyn super::super::service::pacing::ServiceWaitPort,
) -> crate::failures::Result<ContinuousServeOutcome> {
    let stop_marker_path = validate_continuous_start(
        state_root,
        config.topic,
        config.liveness_interval_ms,
        config.max_requests_per_tick,
        config.stop_marker,
    )?;
    let startup = super::super::state::leases::current_startup_receipt(state_root)?;
    let lock_input = super::super::vocabulary::requests::ControlServeInput {
        state_root: std::path::Path::new("continuous"),
        topic: config.topic,
        max_ticks: 1,
        tick_interval_ms: config.liveness_interval_ms,
        max_requests_per_tick: config.max_requests_per_tick,
        supervisor_policy_value: None,
        stop_marker: config.stop_marker,
    };
    let start =
        super::super::service::restarts::start_service_run(state_root, &lock_input, &startup, None, Vec::new())?;

    let mut state = ContinuousLoopState::default();
    loop {
        if config.stop_marker.is_some() && stop_marker_exists(state_root, stop_marker_path.as_ref())? {
            state.has_stopped = true;
            state.diagnostics.push(super::super::service::ticking::STOP_MARKER_OBSERVED.to_owned());
            break;
        }
        if run_continuous_turn(state_root, config.topic, config.max_requests_per_tick, &mut state)? {
            break;
        }
        wait.sleep_ms(config.liveness_interval_ms);
    }

    finish_continuous_run(
        state_root,
        start.service_lock_ref,
        RouterSnapshot {
            bound_endpoint_id: String::new(),
            mounted_alpns: Vec::new(),
            is_gossip_suppressed: true,
        },
        state,
    )
}

struct RouterSnapshot {
    bound_endpoint_id: String,
    mounted_alpns: Vec<Vec<u8>>,
    is_gossip_suppressed: bool,
}

#[derive(Default)]
struct ContinuousLoopState {
    liveness_cycles: u64,
    active_work_turns: u64,
    idle_cycles: u64,
    ingress_receipt_refs: Vec<String>,
    processed_request_refs: Vec<String>,
    undelivered_ingress_refs: Vec<String>,
    has_stopped: bool,
    diagnostics: Vec<String>,
}

fn validate_continuous_start(
    state_root: &crate::node_state::DirectoryRoot,
    topic: &str,
    liveness_interval_ms: u64,
    max_requests_per_tick: u64,
    stop_marker: Option<&str>,
) -> crate::failures::Result<Option<crate::node_state::RelativePath>> {
    super::super::records::guards::validate_service_tick_interval(liveness_interval_ms)?;
    let marker = stop_marker.map(crate::node_state::RelativePath::parse).transpose()?;
    super::super::state::storage::validate_node_id(topic)?;
    super::super::state::storage::ensure_state_layout(state_root)?;
    super::super::records::guards::validate_loop_request_limit(max_requests_per_tick)?;
    super::super::state::leases::require_active_lock(state_root)?;
    Ok(marker)
}

fn finish_continuous_run(
    state_root: &crate::node_state::DirectoryRoot,
    service_lock_ref: String,
    router: RouterSnapshot,
    state: ContinuousLoopState,
) -> crate::failures::Result<ContinuousServeOutcome> {
    super::super::service::draining::remove_service_lock(state_root, &service_lock_ref)?;
    let is_denied = state
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic != super::super::service::ticking::STOP_MARKER_OBSERVED);
    Ok(ContinuousServeOutcome {
        decision: if is_denied { "deny" } else { "pass" }.to_owned(),
        service_lock_ref: Some(service_lock_ref),
        bound_endpoint_id: router.bound_endpoint_id,
        mounted_alpns: router.mounted_alpns,
        gossip_plaintext_peer_data_suppressed: router.is_gossip_suppressed,
        liveness_cycles: state.liveness_cycles,
        active_work_turns: state.active_work_turns,
        idle_cycles: state.idle_cycles,
        ingress_receipt_refs: state.ingress_receipt_refs,
        processed_request_refs: state.processed_request_refs,
        has_stopped: state.has_stopped,
        diagnostics: state.diagnostics,
    })
}

fn denied_continuous_outcome(decision: String, service_lock_ref: Option<String>) -> ContinuousServeOutcome {
    ContinuousServeOutcome {
        decision,
        service_lock_ref,
        diagnostics: vec!["node continuous service runner already active".to_owned()],
        ..ContinuousServeOutcome::default()
    }
}

/// Runs one event-driven cycle: performs ZERO disk writes when idle, and drains pending ingress
/// and control requests only when actual work is present. Returns `true` when the loop should stop.
fn run_continuous_turn(
    state_root: &crate::node_state::DirectoryRoot,
    topic: &str,
    max_requests_per_tick: u64,
    state: &mut ContinuousLoopState,
) -> crate::failures::Result<bool> {
    state.liveness_cycles = state.liveness_cycles.saturating_add(1);
    let lock_path = crate::node_state::RelativePath::parse(super::super::vocabulary::settings::CONTROL_LOCK_FILE)?;
    if !state_root.try_exists(&lock_path)? {
        state.has_stopped = true;
        return Ok(true);
    }
    if !super::super::service::ticking::has_pending_service_work(state_root, topic, &state.undelivered_ingress_refs)? {
        state.idle_cycles = state.idle_cycles.saturating_add(1);
        return Ok(false);
    }
    state.active_work_turns = state.active_work_turns.saturating_add(1);
    drain_pending_ingress(state_root, topic, state)?;
    let loop_run = super::super::lifecycle::submission::run_control_loop_with_root(state_root, max_requests_per_tick)?;
    state.processed_request_refs.extend(loop_run.processed_request_refs);
    if loop_run.is_denied {
        state
            .diagnostics
            .push(format!("node continuous service loop denied receipt={}", loop_run.loop_receipt_ref));
        return Ok(true);
    }
    if loop_run.has_stopped {
        state.has_stopped = true;
        return Ok(true);
    }
    Ok(false)
}

fn drain_pending_ingress(
    state_root: &crate::node_state::DirectoryRoot,
    topic: &str,
    state: &mut ContinuousLoopState,
) -> crate::failures::Result<()> {
    let topic_scope = state_root.control_ingress()?.open_subdir(&crate::node_state::RelativePath::parse(topic)?)?;
    let entries = topic_scope.list_entries()?;
    let mut undelivered = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.kind != crate::node_state::EntryKind::RegularFile {
            continue;
        }
        let bytes = topic_scope.read_entry(&entry, crate::node_state::MAX_NODE_STATE_FILE_BYTES)?;
        let envelope = super::super::preflight::delivery::parse_control_ingress_envelope(
            &super::super::state::storage::decode_preserves(&entry.name, bytes)?,
        )?;
        if state_root
            .try_exists(&super::super::state::paths::control_ingress_receipt_path(&envelope.envelope_ref, "deliver")?)?
        {
            continue;
        }
        match super::super::preflight::delivery::deliver_control_ingress_with_root(
            state_root,
            topic,
            &envelope.envelope_ref,
            None,
        ) {
            Ok(delivered) => state.ingress_receipt_refs.push(delivered.ingress_receipt_ref),
            Err(error) => {
                if !state.undelivered_ingress_refs.contains(&envelope.envelope_ref) {
                    state
                        .diagnostics
                        .push(format!("node continuous ingress delivery {} failed: {error}", envelope.envelope_ref));
                }
                undelivered.push(envelope.envelope_ref);
            }
        }
    }
    state.undelivered_ingress_refs = undelivered;
    Ok(())
}

fn stop_marker_exists(
    state_root: &crate::node_state::DirectoryRoot,
    stop_marker: Option<&crate::node_state::RelativePath>,
) -> crate::failures::Result<bool> {
    match stop_marker {
        Some(path) => state_root.try_exists(path),
        None => Ok(false),
    }
}

fn lock_bridge_input<'a>(
    input: &ContinuousServeInput<'a>,
) -> super::super::vocabulary::requests::ControlServeInput<'a> {
    super::super::vocabulary::requests::ControlServeInput {
        state_root: input.state_root,
        topic: input.topic,
        max_ticks: 1,
        tick_interval_ms: input.liveness_interval_ms,
        max_requests_per_tick: input.max_requests_per_tick,
        supervisor_policy_value: input.supervisor_policy_value,
        stop_marker: input.stop_marker,
    }
}
