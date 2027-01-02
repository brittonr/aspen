use super::*;

struct IrohLoopCtx<'a> {
    input: &'a molten::daemon_core::ControlLiveServeInput<'a>,
    live_ticket_out: Option<&'a std::path::Path>,
    service_host_control_stdio: bool,
    continuous: bool,
    stop_marker_path: Option<&'a molten::node_state::RelativePath>,
    root: &'a molten_node_host::node_state::DirectoryRoot,
    shutdown_signal: &'a molten_node_host::serve_loop::ShutdownSignal,
}

async fn bind_listener_retry<'a>(
    ctx: &IrohLoopCtx<'a>,
) -> molten::failures::Result<molten::daemon_core::BoundControlLiveListener<'a>> {
    let max_attempts: u32 = if ctx.continuous { 10 } else { 1 };
    let mut attempt: u32 = 1;
    loop {
        match molten::daemon_core::bind_control_live_listener(ctx.input).await {
            Ok(bound) => return Ok(bound),
            Err(_err) if attempt < max_attempts && !ctx.shutdown_signal.is_triggered() => {
                let backoff_ms = u64::from(attempt).saturating_mul(50).min(500);
                tokio::time::sleep(std::time::Duration::from_millis(backoff_ms)).await;
                attempt = attempt.saturating_add(1);
            }
            Err(err) => return Err(err),
        }
    }
}

async fn run_iroh_loop(
    ctx: &IrohLoopCtx<'_>,
    hosted: &mut hosting::Session,
) -> molten::failures::Result<Option<molten::daemon_core::ControlLiveServe>> {
    debug_assert!(!ctx.input.topic.is_empty());
    let mut last_served = None;
    let mut is_ready_published = false;
    loop {
        if ctx.continuous
            && (ctx.shutdown_signal.is_triggered()
                || ctx.stop_marker_path.is_some_and(|m| ctx.root.try_exists(m).unwrap_or(false)))
        {
            break;
        }
        let bound = bind_listener_retry(ctx).await?;
        // The ticket is published once the endpoint is bound, so a peer can
        // send while the listener waits. The rename makes it appear whole.
        if let Some(path) = ctx.live_ticket_out {
            super::super::core::write_file_replace(path, &molten::codec::to_text(bound.live_ticket_value())?)?;
        }
        if !is_ready_published {
            println!("node serve live-iroh bound endpoint={}", bound.bound_endpoint_id());
            hosted.publish_ready()?;
            is_ready_published = true;
        }
        if ctx.service_host_control_stdio {
            return stdio::serve(hosted, bound).await;
        }
        let run = bound.serve().await?;
        let has_stopped = run.service.has_stopped;
        last_served = Some(run);
        if !ctx.continuous || has_stopped || ctx.shutdown_signal.is_triggered() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    debug_assert!(is_ready_published || ctx.continuous);
    Ok(last_served)
}

fn emit_serve_receipts(
    served: &molten::daemon_core::ControlLiveServe,
    service_receipt_out: Option<&std::path::Path>,
    receipt_out: Option<&std::path::PathBuf>,
) -> molten::failures::Result<()> {
    if let Some(path) = service_receipt_out {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&served.service.service_receipt_value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(
        receipt_out,
        "node control live listener receipt",
        &served.listener_receipt_value,
    )?;
    println!(
        "node serve live-iroh listener={} service={} endpoint={} events={} transports={} processed={} stopped={}",
        served.listener_receipt_ref,
        served.service.service_receipt_ref,
        served.bound_endpoint_id,
        served.observed_events,
        served.transport_receipt_refs.len(),
        served.service.processed_request_refs.len(),
        if served.service.has_stopped { "yes" } else { "no" }
    );
    debug_assert!(!served.listener_receipt_ref.is_empty());
    debug_assert!(!served.bound_endpoint_id.is_empty());
    Ok(())
}

pub(super) fn serve(
    input: super::super::command::base::Serve,
    supervisor_policy_value: Option<&preserves::IOValue>,
) -> molten::failures::Result<()> {
    let super::super::command::base::Serve {
        state_root,
        linux_observation_selection,
        topic,
        max_requests_per_tick,
        live_max_events,
        live_event_timeout_ms,
        live_bind,
        service_receipt_out,
        live_ticket_out,
        receipt_out,
        service_host_control_stdio,
        continuous,
        stop_marker,
        ..
    } = input;
    debug_assert!(!topic.is_empty());
    let stop_marker_path = stop_marker.as_deref().map(molten::node_state::RelativePath::parse).transpose()?;
    let mut hosted = hosting::Session::open(&state_root, linux_observation_selection.as_deref())?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(molten::failures::Failure::from)?;
    let input = molten::daemon_core::ControlLiveServeInput {
        state_root: &state_root,
        topic: &topic,
        max_events: live_max_events,
        event_timeout_ms: live_event_timeout_ms,
        max_requests_per_tick,
        supervisor_policy_value,
        bind_addr: live_bind,
    };
    let (shutdown_handle, shutdown_signal) = molten_node_host::serve_loop::ShutdownSignal::pair();
    let _signal_watcher = if continuous && !service_host_control_stdio {
        Some(crate::app::shared::signal::ShutdownWatcher::spawn(
            shutdown_handle,
            "aspen-live-iroh-signal-watcher",
        )?)
    } else {
        None
    };
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(&state_root)?;
    let loop_ctx = IrohLoopCtx {
        input: &input,
        live_ticket_out: live_ticket_out.as_deref(),
        service_host_control_stdio,
        continuous,
        stop_marker_path: stop_marker_path.as_ref(),
        root: &root,
        shutdown_signal: &shutdown_signal,
    };
    let served = runtime.block_on(run_iroh_loop(&loop_ctx, &mut hosted));
    drop(_signal_watcher);
    drop(hosted);
    let Some(served) = served? else {
        // EOF closes this explicitly owned session, not a successful listener receipt.
        return Ok(());
    };
    debug_assert!(state_root.exists());
    emit_serve_receipts(&served, service_receipt_out.as_deref(), receipt_out.as_ref())
}
