use super::*;

pub(crate) fn init(input: super::super::command::base::Init) -> molten::failures::Result<()> {
    let super::super::command::base::Init {
        state_root,
        node_id,
        config_out,
        identity_receipt_out,
        profile_resolution_out,
        profile_ref,
        actual_profile_ref,
        profile_source_kind,
        profile_tier,
        profile_schema_id,
        profile_schema_version,
        profile_source_language,
        profile_identity,
        profile_state_root_ref,
        adapter_profiles,
        policy_refs,
        capability_refs,
        resource_refs,
        effect_profile_refs,
        overrideable_fields,
        override_state_root_ref,
    } = input;
    let profile = profile_ref.map(|profile_ref| CheckedNodeProfileCliInput {
        profile_ref,
        actual_profile_ref,
        profile_source_kind,
        profile_tier,
        profile_schema_id,
        profile_schema_version,
        profile_source_language,
        profile_identity,
        profile_state_root_ref,
        adapter_profiles,
        policy_refs,
        capability_refs,
        resource_refs,
        effect_profile_refs,
        overrideable_fields,
    });
    let init = init_node(&state_root, &node_id, profile, override_state_root_ref)?;
    if let Some(path) = config_out.as_ref() {
        crate::cli::shared::io::write_file(path, &molten::codec::to_text(&init.config_value)?)?;
    }
    if let Some(path) = identity_receipt_out.as_ref() {
        crate::cli::shared::io::write_file(path, &molten::codec::to_text(&init.identity_receipt_value)?)?;
    }
    if let Some(path) = profile_resolution_out.as_ref() {
        crate::cli::shared::io::write_file(path, &molten::codec::to_text(&init.profile_resolution_value)?)?;
    }
    println!(
        "node init config={} identity={} identity_receipt={} profile_resolution={} state_root={}",
        init.config_ref,
        init.identity_ref,
        init.identity_receipt_ref,
        init.profile_resolution_ref,
        state_root.display()
    );
    Ok(())
}

/// Initializes the node from the checked profile when one is given, and as a local node otherwise.
fn init_node(
    state_root: &std::path::Path,
    node_id: &str,
    profile: Option<CheckedNodeProfileCliInput>,
    override_state_root_ref: Option<String>,
) -> molten::failures::Result<molten::daemon_core::Init> {
    let Some(profile) = profile else {
        return molten::daemon_core::init_local(&molten::daemon_core::InitInput { state_root, node_id });
    };
    let profile = checked_node_profile_from_cli(profile)?;
    let overrides = molten::node_profile_config_core::Overrides {
        state_root_ref: override_state_root_ref,
        adapters: None,
        policy_refs: None,
    };
    molten::daemon_core::init_with_profile(&molten::daemon_core::ProfileInitInput {
        state_root,
        node_id,
        profile: &profile,
        overrides: &overrides,
    })
}

struct CheckedNodeProfileCliInput {
    profile_ref: String,
    actual_profile_ref: Option<String>,
    profile_source_kind: String,
    profile_tier: String,
    profile_schema_id: String,
    profile_schema_version: String,
    profile_source_language: String,
    profile_identity: Option<String>,
    profile_state_root_ref: Option<String>,
    adapter_profiles: Vec<String>,
    policy_refs: Vec<String>,
    capability_refs: Vec<String>,
    resource_refs: Vec<String>,
    effect_profile_refs: Vec<String>,
    overrideable_fields: Vec<String>,
}

fn checked_node_profile_from_cli(
    input: CheckedNodeProfileCliInput,
) -> molten::failures::Result<molten::node_profile_config_core::Checked> {
    let profile_identity = input.profile_identity.unwrap_or_else(|| "profile-backed-node".to_string());
    let profile_state_root_ref = input.profile_state_root_ref.ok_or_else(|| {
        molten::failures::Failure::invalid_harness("--profile-state-root-ref is required with --profile-ref")
    })?;
    let adapters = parse_adapter_profiles(&input.adapter_profiles)?;
    Ok(molten::node_profile_config_core::Checked {
        profile_ref: input.profile_ref,
        actual_profile_ref: input.actual_profile_ref,
        source_kind: input.profile_source_kind,
        tier: input.profile_tier,
        schema_id: input.profile_schema_id,
        schema_version: input.profile_schema_version,
        source_language: input.profile_source_language,
        profile_identity,
        state_root_ref: profile_state_root_ref,
        adapters,
        policy_refs: input.policy_refs,
        capability_refs: input.capability_refs,
        resource_refs: input.resource_refs,
        effect_profile_refs: input.effect_profile_refs,
        overrideable_fields: input.overrideable_fields,
    })
}

fn parse_adapter_profiles(values: &[String]) -> molten::failures::Result<Vec<molten::kernel::NodeAdapterBinding>> {
    let mut adapters = Vec::with_capacity(values.len());
    for value in values {
        let (name, profile_ref) = value.split_once('=').ok_or_else(|| {
            molten::failures::Failure::invalid_harness("--adapter-profile must use name=blake3:<hash>")
        })?;
        adapters.push(molten::kernel::node_adapter_binding(name, profile_ref)?);
    }
    Ok(adapters)
}

pub(crate) fn run(input: super::super::command::base::Run) -> molten::failures::Result<()> {
    let super::super::command::base::Run {
        state_root,
        startup_out,
        unclean_restart,
    } = input;
    let unclean_restart = match unclean_restart {
        super::super::command::base::UncleanRestart::Deny => molten::daemon_core::UncleanRestart::Deny,
        super::super::command::base::UncleanRestart::Classify => molten::daemon_core::UncleanRestart::Classify,
    };
    let run = molten::daemon_core::run_local_with_restart(
        &molten::daemon_core::RunInput {
            state_root: &state_root,
        },
        unclean_restart,
    )?;
    if let Some(path) = startup_out.as_ref() {
        crate::cli::shared::io::write_file(path, &molten::codec::to_text(&run.startup_value)?)?;
    }
    println!(
        "node run startup={} adapters={} unclean_classification={} state_root={}",
        run.startup_ref,
        run.adapter_receipt_refs.len(),
        run.unclean_classification_ref.as_deref().unwrap_or("none"),
        state_root.display()
    );
    Ok(())
}

pub(crate) fn run_loop(input: super::super::command::base::RunLoop) -> molten::failures::Result<()> {
    let super::super::command::base::RunLoop {
        state_root,
        linux_observation_selection,
        max_requests,
        receipt_out,
        heartbeat_out,
    } = input;
    let mut hosted = hosting::Session::open(&state_root, linux_observation_selection.as_deref())?;
    hosted.publish_ready()?;
    let loop_run = molten::daemon_core::run_control_loop(&molten::daemon_core::ControlLoopInput {
        state_root: &state_root,
        max_requests,
    })?;
    drop(hosted);
    if let Some(path) = heartbeat_out.as_ref() {
        crate::cli::shared::io::write_file(path, &molten::codec::to_text(&loop_run.heartbeat_receipt_value)?)?;
    }
    crate::cli::shared::io::emit_named_receipt(
        receipt_out.as_ref(),
        "node control loop receipt",
        &loop_run.loop_receipt_value,
    )?;
    println!(
        "node run-loop loop_receipt={} heartbeat={} processed={} stopped={}",
        loop_run.loop_receipt_ref,
        loop_run.heartbeat_receipt_ref,
        loop_run.processed_request_refs.len(),
        if loop_run.has_stopped { "yes" } else { "no" }
    );
    Ok(())
}

pub(crate) fn serve(input: super::super::command::base::Serve) -> molten::failures::Result<()> {
    let supervisor_policy_value = input
        .supervisor_policy
        .as_ref()
        .map(|path| crate::cli::shared::io::read_preserves_file(path))
        .transpose()?;
    if input.live_iroh {
        super::status::serve_live(input, supervisor_policy_value.as_ref())
    } else {
        serve_local(&input, supervisor_policy_value.as_ref())
    }
}

fn serve_local(
    input: &super::super::command::base::Serve,
    supervisor_policy_value: Option<&preserves::IOValue>,
) -> molten::failures::Result<()> {
    // A malformed stop marker is refused before source admission or any state effect.
    let stop_marker_path = input.stop_marker.as_deref().map(molten::node_state::RelativePath::parse).transpose()?;
    if input.continuous {
        return serve_local_continuous(input, supervisor_policy_value, stop_marker_path.as_ref());
    }
    let mut hosted = hosting::Session::open(&input.state_root, input.linux_observation_selection.as_deref())?;
    hosted.publish_ready()?;
    let served = molten::daemon_core::serve_control(&molten::daemon_core::ControlServeInput {
        state_root: &input.state_root,
        topic: &input.topic,
        max_ticks: input.max_ticks,
        tick_interval_ms: input.tick_interval_ms,
        max_requests_per_tick: input.max_requests_per_tick,
        supervisor_policy_value,
        stop_marker: input.stop_marker.as_deref(),
    })?;
    drop(hosted);
    crate::cli::shared::io::emit_named_receipt(
        input.receipt_out.as_ref(),
        "node control service run receipt",
        &served.service_receipt_value,
    )?;
    println!(
        "node serve decision={} receipt={} ticks={} heartbeats={} ingress={} loops={} processed={} stopped={}",
        served.decision,
        served.service_receipt_ref,
        served.ticks,
        served.heartbeat_receipt_refs.len(),
        served.ingress_receipt_refs.len(),
        served.loop_receipt_refs.len(),
        served.processed_request_refs.len(),
        if served.has_stopped { "yes" } else { "no" }
    );
    Ok(())
}

fn serve_local_continuous(
    input: &super::super::command::base::Serve,
    supervisor_policy_value: Option<&preserves::IOValue>,
    stop_marker_path: Option<&molten::node_state::RelativePath>,
) -> molten::failures::Result<()> {
    let mut hosted = hosting::Session::open(&input.state_root, input.linux_observation_selection.as_deref())?;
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
