//! Continuous daemon loop state, validation, turn execution, and finalization.

pub(super) struct RouterSnapshot {
    pub(super) bound_endpoint_id: String,
    pub(super) mounted_alpns: Vec<Vec<u8>>,
    pub(super) is_gossip_suppressed: bool,
}

#[derive(Default)]
pub(super) struct ContinuousLoopState {
    pub(super) liveness_cycles: u64,
    pub(super) active_work_turns: u64,
    pub(super) idle_cycles: u64,
    pub(super) ingress_receipt_refs: Vec<String>,
    pub(super) processed_request_refs: Vec<String>,
    pub(super) undelivered_ingress_refs: Vec<String>,
    pub(super) has_stopped: bool,
    pub(super) diagnostics: Vec<String>,
}

pub(super) struct ContinuousStartParams<'a> {
    pub(super) topic: &'a str,
    pub(super) liveness_interval_ms: u64,
    pub(super) max_requests_per_tick: u64,
    pub(super) stop_marker: Option<&'a str>,
}

pub(super) fn validate_continuous_start(
    state_root: &crate::node_state::DirectoryRoot,
    params: &ContinuousStartParams<'_>,
) -> crate::failures::Result<Option<crate::node_state::RelativePath>> {
    super::super::super::records::guards::validate_service_tick_interval(params.liveness_interval_ms)?;
    let marker = params.stop_marker.map(crate::node_state::RelativePath::parse).transpose()?;
    super::super::super::store::storage::validate_node_id(params.topic)?;
    super::super::super::store::storage::ensure_state_layout(state_root)?;
    super::super::super::records::guards::validate_loop_request_limit(params.max_requests_per_tick)?;
    super::super::super::store::leases::require_active_lock(state_root)?;
    Ok(marker)
}

pub(super) async fn run_event_loop<F>(
    state_root: &crate::node_state::DirectoryRoot,
    params: &ContinuousStartParams<'_>,
    work_notify: &tokio::sync::Notify,
    shutdown: F,
) -> crate::failures::Result<ContinuousLoopState>
where
    F: std::future::Future<Output = ()>,
{
    let stop_marker = params.stop_marker.map(crate::node_state::RelativePath::parse).transpose()?;
    let mut state = ContinuousLoopState::default();
    let interval = std::time::Duration::from_millis(params.liveness_interval_ms);
    tokio::pin!(shutdown);

    let mut has_stop_marker = false;
    loop {
        if stop_marker_exists(state_root, stop_marker.as_ref())? {
            state.has_stopped = true;
            has_stop_marker = true;
            break;
        }
        if run_continuous_turn(state_root, params.topic, params.max_requests_per_tick, &mut state)? {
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
    if has_stop_marker {
        state.diagnostics.push(super::super::super::ops::ticking::STOP_MARKER_OBSERVED.to_owned());
    }
    debug_assert!(state.has_stopped || !state.diagnostics.is_empty());
    debug_assert!(params.liveness_interval_ms > 0);
    Ok(state)
}

pub(super) fn finish_continuous_run(
    state_root: &crate::node_state::DirectoryRoot,
    service_lock_ref: String,
    router: RouterSnapshot,
    state: ContinuousLoopState,
) -> crate::failures::Result<super::ContinuousServeOutcome> {
    super::super::super::ops::draining::remove_service_lock(state_root, &service_lock_ref)?;
    let is_denied = state
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic != super::super::super::ops::ticking::STOP_MARKER_OBSERVED);
    debug_assert!(!service_lock_ref.is_empty());
    debug_assert!(!is_denied || !state.diagnostics.is_empty());
    Ok(super::ContinuousServeOutcome {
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

pub(super) fn denied_continuous_outcome(
    decision: String,
    service_lock_ref: Option<String>,
) -> super::ContinuousServeOutcome {
    super::ContinuousServeOutcome {
        decision,
        service_lock_ref,
        diagnostics: vec!["node continuous service runner already active".to_owned()],
        ..super::ContinuousServeOutcome::default()
    }
}

/// Runs one event-driven cycle: performs ZERO disk writes when idle, and drains pending ingress
/// and control requests only when actual work is present. Returns `true` when the loop should stop.
pub(super) fn run_continuous_turn(
    state_root: &crate::node_state::DirectoryRoot,
    topic: &str,
    max_requests_per_tick: u64,
    state: &mut ContinuousLoopState,
) -> crate::failures::Result<bool> {
    state.liveness_cycles = state.liveness_cycles.saturating_add(1);
    let lock_path =
        crate::node_state::RelativePath::parse(super::super::super::vocabulary::settings::CONTROL_LOCK_FILE)?;
    if !state_root.try_exists(&lock_path)? {
        state.has_stopped = true;
        return Ok(true);
    }
    if !super::super::super::ops::ticking::has_pending_service_work(state_root, topic, &state.undelivered_ingress_refs)?
    {
        state.idle_cycles = state.idle_cycles.saturating_add(1);
        return Ok(false);
    }
    state.active_work_turns = state.active_work_turns.saturating_add(1);
    drain_pending_ingress(state_root, topic, state)?;
    let loop_run =
        super::super::super::lifecycle::submission::run_control_loop_with_root(state_root, max_requests_per_tick)?;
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
    debug_assert!(state.active_work_turns > 0);
    debug_assert!(!loop_run.is_denied);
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
        let envelope = super::super::super::checks::delivery::parse_control_ingress_envelope(
            &super::super::super::store::storage::decode_preserves(&entry.name, bytes)?,
        )?;
        if state_root.try_exists(&super::super::super::store::paths::control_ingress_receipt_path(
            &envelope.envelope_ref,
            super::super::super::store::paths::IngressReceiptPhase::Deliver,
        )?)? {
            continue;
        }
        match super::super::super::checks::delivery::deliver_control_ingress_with_root(
            state_root,
            super::super::super::checks::delivery::IngressEnvelopeTarget {
                topic,
                envelope_ref: &envelope.envelope_ref,
            },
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
    debug_assert!(!topic.is_empty());
    debug_assert!(state.undelivered_ingress_refs.iter().all(|r| !r.is_empty()));
    Ok(())
}

pub(super) fn stop_marker_exists(
    state_root: &crate::node_state::DirectoryRoot,
    stop_marker: Option<&crate::node_state::RelativePath>,
) -> crate::failures::Result<bool> {
    match stop_marker {
        Some(path) => state_root.try_exists(path),
        None => Ok(false),
    }
}

pub(super) fn lock_bridge_input<'a>(
    input: &super::ContinuousServeInput<'a>,
) -> super::super::super::vocabulary::requests::ControlServeInput<'a> {
    super::super::super::vocabulary::requests::ControlServeInput {
        state_root: input.state_root,
        topic: input.topic,
        max_ticks: 1,
        tick_interval_ms: input.liveness_interval_ms,
        max_requests_per_tick: input.max_requests_per_tick,
        supervisor_policy_value: input.supervisor_policy_value,
        stop_marker: input.stop_marker,
    }
}
