pub(super) fn serve_local_continuous(
    input: &super::super::super::command::base::Serve,
    supervisor_policy_value: Option<&preserves::IOValue>,
    stop_marker_path: Option<&molten::node_state::RelativePath>,
) -> molten::failures::Result<()> {
    let mut hosted =
        super::super::hosting::Session::open(&input.state_root, input.linux_observation_selection.as_deref())?;
    hosted.publish_ready()?;

    let root = molten_node_host::node_state::DirectoryRoot::open_existing(&input.state_root)?;
    let (shutdown_handle, shutdown_signal) = molten_node_host::serve_loop::ShutdownSignal::pair();
    let _signal_watcher = ContinuousSignalWatcher::spawn(shutdown_handle)?;
    let sink = molten_node_host::observability::StderrJsonSink;
    let controller = molten_node_host::serve_loop::ServeLoopController::new(
        molten_node_host::serve_loop::ServeLoopConfig {
            mode: molten_node_host::serve_loop::ServeLoopMode::Continuous,
            idle_backoff: std::time::Duration::from_millis(input.tick_interval_ms),
            wal_check_enabled: true,
        },
        shutdown_signal,
        &sink,
    );

    let summary = controller.run(
        || molten_node_host::serve_loop::verify_state_root_wal(&root),
        |_tick| {
            if let Some(marker) = stop_marker_path
                && root.try_exists(marker)?
            {
                return Ok(molten_node_host::serve_loop::ServeTickOutcome::StopRequested);
            }
            let served = molten::daemon_core::serve_control(&molten::daemon_core::ControlServeInput {
                state_root: &input.state_root,
                topic: &input.topic,
                max_ticks: 1,
                tick_interval_ms: input.tick_interval_ms,
                max_requests_per_tick: input.max_requests_per_tick,
                supervisor_policy_value,
                stop_marker: input.stop_marker.as_deref(),
            })?;
            if served.has_stopped {
                Ok(molten_node_host::serve_loop::ServeTickOutcome::StopRequested)
            } else if served.processed_request_refs.is_empty() {
                Ok(molten_node_host::serve_loop::ServeTickOutcome::Idle)
            } else {
                Ok(molten_node_host::serve_loop::ServeTickOutcome::WorkDone {
                    processed: served.processed_request_refs.len() as u64,
                })
            }
        },
    )?;

    drop(_signal_watcher);
    drop(hosted);
    println!(
        "node serve continuous ticks={} processed={} exit={:?} wal={:?}",
        summary.ticks_executed, summary.total_processed, summary.exit_reason, summary.wal_status
    );
    Ok(())
}

struct ContinuousSignalWatcher {
    cancel_tx: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ContinuousSignalWatcher {
    fn spawn(shutdown_handle: molten_node_host::serve_loop::ShutdownHandle) -> molten::failures::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(molten::failures::Failure::from)?;
        let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel();
        let thread = std::thread::Builder::new()
            .name(String::from("aspen-serve-signal-watcher"))
            .spawn(move || {
                runtime.block_on(wait_for_shutdown_signal(shutdown_handle, cancel_rx));
            })
            .map_err(molten::failures::Failure::from)?;
        Ok(Self {
            cancel_tx: Some(cancel_tx),
            thread: Some(thread),
        })
    }
}

impl Drop for ContinuousSignalWatcher {
    fn drop(&mut self) {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

async fn wait_for_shutdown_signal(
    shutdown_handle: molten_node_host::serve_loop::ShutdownHandle,
    mut cancel_rx: tokio::sync::oneshot::Receiver<()>,
) {
    #[cfg(unix)]
    {
        let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
        tokio::select! {
            _ = &mut cancel_rx => {}
            _ = tokio::signal::ctrl_c() => {
                shutdown_handle.trigger();
            }
            _ = async {
                match sigterm.as_mut() {
                    Some(stream) => {
                        let _ = stream.recv().await;
                    }
                    None => std::future::pending::<()>().await,
                }
            } => {
                shutdown_handle.trigger();
            }
        }
    }
    #[cfg(not(unix))]
    {
        tokio::select! {
            _ = &mut cancel_rx => {}
            _ = tokio::signal::ctrl_c() => {
                shutdown_handle.trigger();
            }
        }
    }
}
