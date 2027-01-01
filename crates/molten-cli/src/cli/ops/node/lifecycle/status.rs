use super::*;

struct LiveIrohLoopCtx<'a> {
    input: &'a molten::daemon_core::ControlLiveServeInput<'a>,
    live_ticket_out: Option<&'a std::path::Path>,
    service_host_control_stdio: bool,
    continuous: bool,
    stop_marker_path: Option<&'a molten::node_state::RelativePath>,
    root: &'a molten_node_host::node_state::DirectoryRoot,
    shutdown_signal: &'a molten_node_host::serve_loop::ShutdownSignal,
}

async fn bind_live_listener_retry<'a>(
    ctx: &LiveIrohLoopCtx<'a>,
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

async fn run_live_iroh_loop(
    ctx: &LiveIrohLoopCtx<'_>,
    hosted: &mut hosting::Session,
) -> molten::failures::Result<Option<molten::daemon_core::ControlLiveServe>> {
    let mut last_served = None;
    let mut published_ready = false;
    loop {
        if ctx.continuous
            && (ctx.shutdown_signal.is_triggered()
                || ctx.stop_marker_path.is_some_and(|m| ctx.root.try_exists(m).unwrap_or(false)))
        {
            break;
        }
        let bound = bind_live_listener_retry(ctx).await?;
        // The ticket is published once the endpoint is bound, so a peer can
        // send while the listener waits. The rename makes it appear whole.
        if let Some(path) = ctx.live_ticket_out {
            super::super::core::write_file_replace(path, &molten::codec::to_text(bound.live_ticket_value())?)?;
        }
        if !published_ready {
            println!("node serve live-iroh bound endpoint={}", bound.bound_endpoint_id());
            hosted.publish_ready()?;
            published_ready = true;
        }
        if ctx.service_host_control_stdio {
            return stdio::serve(hosted, bound).await;
        }
        let run = bound.serve().await?;
        let stopped = run.service.has_stopped;
        last_served = Some(run);
        if !ctx.continuous || stopped || ctx.shutdown_signal.is_triggered() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Ok(last_served)
}

fn emit_live_serve_receipts(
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

pub(super) fn serve_live(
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
        Some(crate::app::shared::signal::ShutdownSignalWatcher::spawn(
            shutdown_handle,
            "aspen-live-iroh-signal-watcher",
        )?)
    } else {
        None
    };
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(&state_root)?;
    let loop_ctx = LiveIrohLoopCtx {
        input: &input,
        live_ticket_out: live_ticket_out.as_deref(),
        service_host_control_stdio,
        continuous,
        stop_marker_path: stop_marker_path.as_ref(),
        root: &root,
        shutdown_signal: &shutdown_signal,
    };
    let served = runtime.block_on(run_live_iroh_loop(&loop_ctx, &mut hosted));
    drop(_signal_watcher);
    drop(hosted);
    let Some(served) = served? else {
        // EOF closes this explicitly owned session, not a successful listener receipt.
        return Ok(());
    };
    emit_live_serve_receipts(&served, service_receipt_out.as_deref(), receipt_out.as_ref())
}

pub(crate) fn status(input: super::super::command::base::Status) -> molten::failures::Result<()> {
    let super::super::command::base::Status {
        state_root,
        health_out,
        receipt_out,
        failure_receipt_out,
        read_only,
    } = input;
    if read_only {
        return crate::cli_status::run(crate::cli_status::StatusArgs {
            state_root,
            json: false,
        });
    }
    let status = match molten::daemon_core::status_local(&molten::daemon_core::StatusInput {
        state_root: &state_root,
    }) {
        Ok(status) => status,
        Err(error) => {
            if let (
                Some(out),
                molten::failures::Failure::NodeStatusHealthOpenDenied {
                    path,
                    errno: 13,
                    startup_ref,
                    config_ref,
                    binding_ref,
                },
            ) = (failure_receipt_out.as_ref(), &error)
            {
                publish_status_open_denial(&StatusOpenDenialInput {
                    out,
                    state_root: &state_root,
                    target: path,
                    startup_ref,
                    config_ref,
                    binding_ref,
                })?;
            }
            return Err(error);
        }
    };
    if let Some(path) = health_out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&status.health_value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(
        receipt_out.as_ref(),
        "node control receipt",
        &status.control_receipt_value,
    )?;
    println!(
        "node status {} health={} control_receipt={}",
        status.status, status.health_ref, status.control_receipt_ref
    );
    debug_assert!(!status.health_ref.is_empty());
    debug_assert!(!status.control_receipt_ref.is_empty());
    Ok(())
}

fn publish_status_open_denial(input: &StatusOpenDenialInput<'_>) -> molten::failures::Result<()> {
    let StatusOpenDenialInput {
        out,
        state_root,
        target,
        startup_ref,
        config_ref,
        binding_ref,
    } = *input;
    let parent = out
        .parent()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("attempt output needs a parent"))?;
    let parent = std::fs::canonicalize(parent).map_err(molten::failures::Failure::from)?;
    let root = std::fs::canonicalize(state_root).map_err(molten::failures::Failure::from)?;
    if !out.is_absolute() || parent.starts_with(&root) {
        return Err(molten::failures::Failure::invalid_harness("attempt output must be outside the protected root"));
    }
    let identity = capture_process_identity()?;
    let executable = std::env::current_exe().map_err(molten::failures::Failure::from)?;
    let executable_path = executable
        .to_str()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("executing binary path is not UTF-8"))?;
    let executable_ref = capture_process_executable_ref()?;
    let root_path = root
        .to_str()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("state root path is not UTF-8"))?;
    let value = molten::machine::node_state_permission_attempt_value(&molten::machine::NodeStateAttemptInput {
        state_root: root_path,
        target,
        startup_ref,
        config_ref,
        binding_ref,
        executable_path,
        executable_ref: &executable_ref,
        effective_uid: identity.uid,
        effective_gid: identity.gid,
        groups: &identity.groups,
        cap_eff: &identity.cap_eff,
        errno: 13,
    })?;
    let name = out
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(|| molten::failures::Failure::invalid_harness("attempt output needs a UTF-8 leaf"))?;
    let output = molten::node_state::DirectoryRoot::open_existing(&parent)?;
    debug_assert!(!parent.starts_with(&root));
    debug_assert!(!executable_ref.is_empty());
    output.write_new(&molten::node_state::RelativePath::parse(name)?, molten::codec::to_text(&value)?.as_bytes())
}

pub(crate) fn control_history(input: super::super::command::base::History) -> molten::failures::Result<()> {
    let history = molten::daemon_core::control_history_local(&molten::daemon_core::ControlHistoryInput {
        state_root: &input.state_root,
    })?;
    println!(
        "node control-history deliveries={} pending={} processed={}",
        history.deliveries.len(),
        history.pending_request_refs.len(),
        history.processed.len()
    );
    for delivery in &history.deliveries {
        println!(
            "delivery envelope={} request={} peer={} sequence={} decision={} phase={}",
            delivery.envelope_ref,
            delivery.request_ref,
            delivery.from_peer,
            delivery.sequence,
            delivery.decision,
            delivery.phase
        );
    }
    for request_ref in &history.pending_request_refs {
        println!("pending request={request_ref}");
    }
    for processed in &history.processed {
        println!(
            "processed request={} decision={} receipt={}",
            processed.request_ref, processed.decision, processed.receipt_ref
        );
    }
    debug_assert!(input.state_root.exists());
    debug_assert!(history.processed.iter().all(|item| !item.receipt_ref.is_empty()));
    Ok(())
}

pub(crate) fn stop(input: super::super::command::base::Stop) -> molten::failures::Result<()> {
    let super::super::command::base::Stop {
        state_root,
        shutdown_out,
        receipt_out,
    } = input;
    let stop = molten::daemon_core::stop_local(&molten::daemon_core::StopInput {
        state_root: &state_root,
    })?;
    if let Some(path) = shutdown_out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&stop.shutdown_value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(
        receipt_out.as_ref(),
        "node control receipt",
        &stop.control_receipt_value,
    )?;
    println!("node stop shutdown={} control_receipt={}", stop.shutdown_ref, stop.control_receipt_ref);
    debug_assert!(!stop.shutdown_ref.is_empty());
    debug_assert!(!stop.control_receipt_ref.is_empty());
    Ok(())
}

pub(crate) fn show(input: super::super::command::base::Show) -> molten::failures::Result<()> {
    let value = crate::app::shared::io::read_preserves_file(&input.artifact)?;
    println!("{}", molten::daemon_core::summary(&value)?);
    Ok(())
}
