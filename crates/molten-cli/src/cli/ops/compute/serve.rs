//! Live periodic `molten compute serve` daemon emitting Kiln-compatible
//! `molten.compute.offer.v1` JSON via symlink-safe atomic publish.

/// CLI arguments for `molten compute serve`.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct ComputeServeArgs {
    /// Destination path for the atomically published `molten.compute.offer.v1` JSON file.
    #[arg(long, default_value = molten_node_host::compute_agent::DEFAULT_COMPUTE_OFFER_PATH)]
    pub(crate) offer_path: std::path::PathBuf,
    /// Periodic probe and publish cadence in seconds (bounded to `1..=3600`).
    #[arg(long, default_value_t = 2)]
    pub(crate) interval_secs: u64,
    /// Optional durable reservation ledger root directory.
    #[arg(long)]
    pub(crate) state_root: Option<std::path::PathBuf>,
    /// Probe once, atomically write the offer JSON, print summary JSON to stdout, and exit cleanly.
    #[arg(long)]
    pub(crate) once: bool,
    /// Optional bounded tick count for deterministic tests.
    #[arg(long)]
    pub(crate) max_ticks: Option<u64>,
    /// Optional logical host identifier override.
    #[arg(long)]
    pub(crate) host_id: Option<String>,
    /// Optional authority identifier override.
    #[arg(long)]
    pub(crate) authority_id: Option<String>,
}

/// Machine-readable summary printed to stdout when `molten compute serve` completes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ComputeServeSummary {
    pub schema: String,
    pub host_id: String,
    pub offer_path: String,
    pub ticks_completed: u64,
    pub revision: u64,
    pub topology_generation: u64,
    pub observed_at_ms: u64,
    pub accelerators_count: usize,
    pub peer_links_count: usize,
    pub bytes_written: u64,
    pub active_reservations: u64,
}

pub(super) fn run_serve(args: &ComputeServeArgs) -> molten::failures::Result<()> {
    let (shutdown_handle, shutdown_signal) = molten_node_host::serve_loop::ShutdownSignal::pair();
    let _signal_watcher = if args.once {
        None
    } else {
        Some(ComputeServeSignalWatcher::spawn(shutdown_handle)?)
    };
    let summary = execute_serve_loop(args, &shutdown_signal)?;
    let rendered = serde_json::to_string_pretty(&summary)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    println!("{rendered}");
    Ok(())
}

fn validate_serve_args(args: &ComputeServeArgs) -> molten::failures::Result<()> {
    if args.interval_secs < molten_node_host::compute_agent::MIN_SERVE_INTERVAL_SECS
        || args.interval_secs > molten_node_host::compute_agent::MAX_SERVE_INTERVAL_SECS
    {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "serve --interval-secs must be within {}..={}",
            molten_node_host::compute_agent::MIN_SERVE_INTERVAL_SECS,
            molten_node_host::compute_agent::MAX_SERVE_INTERVAL_SECS
        )));
    }
    if let Some(max_ticks) = args.max_ticks {
        if max_ticks == 0 {
            return Err(molten::failures::Failure::invalid_harness("serve --max-ticks must be at least 1"));
        }
        if args.once && max_ticks != 1 {
            return Err(molten::failures::Failure::invalid_harness(
                "serve --once cannot be combined with --max-ticks != 1",
            ));
        }
    }
    if let Some(host_id) = args.host_id.as_deref() {
        super::input::validate_cli_id(host_id, "--host-id")?;
    }
    if let Some(authority_id) = args.authority_id.as_deref() {
        super::input::validate_cli_id(authority_id, "--authority-id")?;
    }
    if let Some(state_root) = args.state_root.as_deref() {
        let _root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    }
    Ok(())
}

struct ServeRuntime {
    probe: molten::compute_capacity::LiveHostComputeProbe,
    agent: molten_node_host::compute_agent::ComputeAgent,
    sink: molten_node_host::observability::BufferedTelemetrySink,
    interval_ms: u64,
    last_agent_ms: Option<u64>,
    ticks_completed: u64,
}

impl ServeRuntime {
    fn new(args: &ComputeServeArgs) -> molten::failures::Result<Self> {
        let resolved_host = args
            .host_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .map(String::from)
            .unwrap_or_else(molten_node_host::compute_agent::host_fs::read_hostname);
        let resolved_authority = args
            .authority_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .map(String::from)
            .unwrap_or_else(|| format!("authority:{resolved_host}"));
        let interval_ms = args.interval_secs.saturating_mul(1_000);
        let offer_ttl_secs =
            molten_node_host::compute_agent::DEFAULT_OFFER_TTL_SECS.max(args.interval_secs.saturating_mul(3));
        let mut probe_config = molten::compute_capacity::ProbeConfig::new(resolved_authority);
        probe_config.offer_ttl_ticks = offer_ttl_secs;
        let mut probe = molten::compute_capacity::LiveHostComputeProbe::new(probe_config, Some(resolved_host.clone()));
        if let Some(state_root) = args.state_root.as_ref() {
            probe = probe.with_work_root(state_root.clone());
        }
        let agent =
            molten_node_host::compute_agent::ComputeAgent::new(molten_node_host::compute_agent::ComputeAgentConfig {
                host_id: resolved_host,
                publish_interval_ms: interval_ms,
                offer_ttl_secs,
            })?;
        Ok(Self {
            probe,
            agent,
            sink: molten_node_host::observability::BufferedTelemetrySink::new(64),
            interval_ms,
            last_agent_ms: None,
            ticks_completed: 0,
        })
    }

    fn run_tick(&mut self, args: &ComputeServeArgs) -> molten::failures::Result<ComputeServeSummary> {
        let observed_at_ms = molten_node_host::compute_agent::host_fs::now_epoch_millis();
        let agent_now_ms = self
            .last_agent_ms
            .map_or(observed_at_ms, |prev| observed_at_ms.max(prev.saturating_add(self.interval_ms)));
        let mut probed_slot: Option<molten::compute_capacity::ProbedHostCapacity> = None;
        let _outcome = self.agent.tick_publish(agent_now_ms, &self.sink, |_now_secs| {
            let probed =
                self.probe.probe_now().map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
            let offer = probed.offer.clone();
            probed_slot = Some(probed);
            Ok(offer)
        })?;
        self.last_agent_ms = Some(agent_now_ms);

        let probed = probed_slot.ok_or_else(|| {
            molten::failures::Failure::invalid_harness("compute serve tick did not produce a probed host offer")
        })?;
        if let Some(state_root) = args.state_root.as_deref() {
            let live_reservations = super::load_live_reservations_readonly(state_root, probed.offer.observed_at)?;
            let live_ids: std::collections::BTreeSet<&str> = live_reservations
                .iter()
                .filter(|rec| rec.host_id == probed.offer.host_id)
                .map(|rec| rec.allocation_id.as_str())
                .collect();
            for existing_id in self.agent.ledger().active_allocation_ids(&probed.offer.host_id) {
                if !live_ids.contains(existing_id.as_str()) {
                    let _ = self.agent.ledger_mut().remove_reservation(&existing_id);
                }
            }
            for rec in &live_reservations {
                if rec.host_id == probed.offer.host_id {
                    let alloc = super::book::persisted_to_allocation(rec, &probed);
                    self.agent.ledger_mut().record_reservation(alloc)?;
                }
            }
            let _ = self.agent.ledger_mut().reap_expired(probed.offer.observed_at);
        }

        let deductions = self.agent.ledger().host_reservation_deductions(&probed.offer.host_id);
        let fleet_offer = molten::compute_capacity::project_fleet_gres_offer(
            &probed.inventory,
            &probed.offer.views,
            deductions,
            probed.offer.revision,
            probed.offer.topology_generation,
            observed_at_ms,
        );
        let offer_bytes = fleet_offer.to_bounded_json_bytes()?;
        let bytes_written =
            molten_node_host::compute_agent::host_fs::publish_compute_offer_atomic(&args.offer_path, &offer_bytes)?;
        self.ticks_completed = self.ticks_completed.saturating_add(1);
        let metrics = self.agent.metrics();
        Ok(ComputeServeSummary {
            schema: fleet_offer.schema,
            host_id: fleet_offer.host_id,
            offer_path: args.offer_path.display().to_string(),
            ticks_completed: self.ticks_completed,
            revision: fleet_offer.revision,
            topology_generation: fleet_offer.topology_generation,
            observed_at_ms: fleet_offer.observed_at_ms,
            accelerators_count: fleet_offer.accelerators.len(),
            peer_links_count: fleet_offer.peer_links.len(),
            bytes_written,
            active_reservations: metrics.reservations_active,
        })
    }
}

pub(super) fn execute_serve_loop(
    args: &ComputeServeArgs,
    shutdown_signal: &molten_node_host::serve_loop::ShutdownSignal,
) -> molten::failures::Result<ComputeServeSummary> {
    validate_serve_args(args)?;
    let mut runtime = ServeRuntime::new(args)?;
    let max_ticks = if args.once { Some(1) } else { args.max_ticks };

    loop {
        let summary = runtime.run_tick(args)?;
        if max_ticks.is_some_and(|limit| summary.ticks_completed >= limit) {
            return Ok(summary);
        }
        if shutdown_signal.wait_timeout(std::time::Duration::from_secs(args.interval_secs)) {
            return Ok(summary);
        }
    }
}

struct ComputeServeSignalWatcher {
    cancel_tx: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ComputeServeSignalWatcher {
    fn spawn(shutdown_handle: molten_node_host::serve_loop::ShutdownHandle) -> molten::failures::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(molten::failures::Failure::from)?;
        let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel();
        let thread = std::thread::Builder::new()
            .name(String::from("aspen-compute-serve-signal"))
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

impl Drop for ComputeServeSignalWatcher {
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

#[cfg(test)]
#[path = "serve/tests.rs"]
mod tests;
