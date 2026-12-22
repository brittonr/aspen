//! Live periodic `molten compute serve` daemon emitting Kiln-compatible
//! `molten.compute.offer.v1` JSON via symlink-safe atomic publish.

use std::path::PathBuf;
use std::time::Duration;

use molten::compute_capacity::LiveHostComputeProbe;
use molten::compute_capacity::ProbeConfig;
use molten::compute_capacity::ProbedHostCapacity;
use molten::compute_capacity::project_fleet_gres_offer;
use molten_node_host::compute_agent::ComputeAgent;
use molten_node_host::compute_agent::ComputeAgentConfig;
use molten_node_host::compute_agent::DEFAULT_COMPUTE_OFFER_PATH;
use molten_node_host::compute_agent::DEFAULT_OFFER_TTL_SECS;
use molten_node_host::compute_agent::MAX_SERVE_INTERVAL_SECS;
use molten_node_host::compute_agent::MIN_SERVE_INTERVAL_SECS;
use molten_node_host::compute_agent::host_fs;
use molten_node_host::observability::BufferedTelemetrySink;
use molten_node_host::serve_loop::ShutdownHandle;
use molten_node_host::serve_loop::ShutdownSignal;

use super::load_live_reservations_readonly;
use super::persisted_to_allocation;
use super::validate_cli_id;

/// CLI arguments for `molten compute serve`.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct ComputeServeArgs {
    /// Destination path for the atomically published `molten.compute.offer.v1` JSON file.
    #[arg(long, default_value = DEFAULT_COMPUTE_OFFER_PATH)]
    pub(crate) offer_path: PathBuf,
    /// Periodic probe and publish cadence in seconds (bounded to `1..=3600`).
    #[arg(long, default_value_t = 2)]
    pub(crate) interval_secs: u64,
    /// Optional durable reservation ledger root directory.
    #[arg(long)]
    pub(crate) state_root: Option<PathBuf>,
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
    pub bytes_written: usize,
    pub active_reservations: u64,
}

pub(super) fn run_serve(args: &ComputeServeArgs) -> molten::failures::Result<()> {
    let (shutdown_handle, shutdown_signal) = ShutdownSignal::pair();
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

pub(super) fn execute_serve_loop(
    args: &ComputeServeArgs,
    shutdown_signal: &ShutdownSignal,
) -> molten::failures::Result<ComputeServeSummary> {
    if args.interval_secs < MIN_SERVE_INTERVAL_SECS || args.interval_secs > MAX_SERVE_INTERVAL_SECS {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "serve --interval-secs must be within {MIN_SERVE_INTERVAL_SECS}..={MAX_SERVE_INTERVAL_SECS}"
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
        validate_cli_id(host_id, "--host-id")?;
    }
    if let Some(authority_id) = args.authority_id.as_deref() {
        validate_cli_id(authority_id, "--authority-id")?;
    }
    if let Some(state_root) = args.state_root.as_deref() {
        let _root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    }

    let resolved_host = args
        .host_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .map(String::from)
        .unwrap_or_else(host_fs::read_hostname);
    let resolved_authority = args
        .authority_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("authority:{resolved_host}"));

    let interval_ms = args.interval_secs.saturating_mul(1_000);
    let offer_ttl_secs = DEFAULT_OFFER_TTL_SECS.max(args.interval_secs.saturating_mul(3));
    let mut probe_config = ProbeConfig::new(resolved_authority);
    probe_config.offer_ttl_ticks = offer_ttl_secs;
    let mut probe = LiveHostComputeProbe::new(probe_config, Some(resolved_host.clone()));
    let mut agent = ComputeAgent::new(ComputeAgentConfig {
        host_id: resolved_host,
        publish_interval_ms: interval_ms,
        offer_ttl_secs,
    })?;
    let sink = BufferedTelemetrySink::new(64);
    let max_ticks = if args.once { Some(1) } else { args.max_ticks };

    let mut ticks_completed = 0_u64;
    let mut last_agent_ms: Option<u64> = None;

    loop {
        let observed_at_ms = host_fs::now_epoch_millis();
        let agent_now_ms =
            last_agent_ms.map_or(observed_at_ms, |prev| observed_at_ms.max(prev.saturating_add(interval_ms)));

        let mut probed_slot: Option<ProbedHostCapacity> = None;
        let _outcome = agent.tick_publish(agent_now_ms, &sink, |_now_secs| {
            let probed =
                probe.probe_now().map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
            let offer = probed.offer.clone();
            probed_slot = Some(probed);
            Ok(offer)
        })?;
        last_agent_ms = Some(agent_now_ms);

        let probed = probed_slot.ok_or_else(|| {
            molten::failures::Failure::invalid_harness("compute serve tick did not produce a probed host offer")
        })?;

        if let Some(state_root) = args.state_root.as_deref() {
            let live_reservations = load_live_reservations_readonly(state_root, probed.offer.observed_at)?;
            for rec in &live_reservations {
                if rec.host_id == probed.offer.host_id {
                    let alloc = persisted_to_allocation(rec, &probed);
                    let _ = agent.ledger_mut().record_reservation(alloc);
                }
            }
            let _ = agent.ledger_mut().reap_expired(probed.offer.observed_at);
        }

        let fleet_offer = project_fleet_gres_offer(
            &probed.inventory,
            probed.offer.revision,
            probed.offer.topology_generation,
            observed_at_ms,
        );
        let offer_bytes = fleet_offer.to_bounded_json_bytes()?;
        let bytes_written = host_fs::publish_compute_offer_atomic(&args.offer_path, &offer_bytes)?;

        ticks_completed = ticks_completed.saturating_add(1);
        let metrics = agent.metrics();
        let summary = ComputeServeSummary {
            schema: fleet_offer.schema,
            host_id: fleet_offer.host_id,
            offer_path: args.offer_path.display().to_string(),
            ticks_completed,
            revision: fleet_offer.revision,
            topology_generation: fleet_offer.topology_generation,
            observed_at_ms: fleet_offer.observed_at_ms,
            accelerators_count: fleet_offer.accelerators.len(),
            peer_links_count: fleet_offer.peer_links.len(),
            bytes_written,
            active_reservations: metrics.reservations_active,
        };

        if max_ticks.is_some_and(|limit| ticks_completed >= limit) {
            return Ok(summary);
        }
        if shutdown_signal.wait_timeout(Duration::from_secs(args.interval_secs)) {
            return Ok(summary);
        }
    }
}

struct ComputeServeSignalWatcher {
    cancel_tx: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ComputeServeSignalWatcher {
    fn spawn(shutdown_handle: ShutdownHandle) -> molten::failures::Result<Self> {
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

async fn wait_for_shutdown_signal(shutdown_handle: ShutdownHandle, mut cancel_rx: tokio::sync::oneshot::Receiver<()>) {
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
mod tests {
    use molten_node_host::compute_agent::MAX_COMPUTE_OFFER_PUBLISH_BYTES;

    use super::*;

    fn base_args(offer_path: PathBuf) -> ComputeServeArgs {
        ComputeServeArgs {
            offer_path,
            interval_secs: 1,
            state_root: None,
            once: true,
            max_ticks: None,
            host_id: None,
            authority_id: None,
        }
    }

    #[test]
    fn compute_serve_once_writes_valid_kiln_compatible_offer_json() {
        let dir = tempfile::tempdir().expect("tempdir");
        let offer_path = dir.path().join("compute-offer.v1.json");
        let (_handle, signal) = ShutdownSignal::pair();

        let summary = execute_serve_loop(&base_args(offer_path.clone()), &signal).expect("serve once");
        assert_eq!(summary.schema, "molten.compute.offer.v1");
        assert_eq!(summary.ticks_completed, 1);
        assert_eq!(summary.revision, 1);
        assert_eq!(summary.topology_generation, 1);
        assert!(summary.observed_at_ms > 0);
        assert!(summary.bytes_written > 0 && summary.bytes_written <= MAX_COMPUTE_OFFER_PUBLISH_BYTES);

        let meta = std::fs::symlink_metadata(&offer_path).expect("metadata");
        assert!(meta.is_file() && !meta.file_type().is_symlink());
        let raw = std::fs::read(&offer_path).expect("read offer");
        assert!(raw.len() <= MAX_COMPUTE_OFFER_PUBLISH_BYTES);

        let parsed: serde_json::Value = serde_json::from_slice(&raw).expect("valid json");
        let obj = parsed.as_object().expect("json object");
        let expected_keys: std::collections::BTreeSet<&str> = [
            "schema",
            "host_id",
            "revision",
            "topology_generation",
            "observed_at_ms",
            "accelerators",
            "warm_model_digests",
            "kv_cache_prefixes",
            "peer_links",
        ]
        .into_iter()
        .collect();
        let actual_keys: std::collections::BTreeSet<&str> = obj.keys().map(String::as_str).collect();
        assert_eq!(actual_keys, expected_keys);
        assert_eq!(parsed["schema"], "molten.compute.offer.v1");
        assert_eq!(parsed["revision"], 1);
        assert_eq!(parsed["topology_generation"], 1);
    }

    #[test]
    fn compute_serve_multi_tick_increments_revision_monotonically() {
        let dir = tempfile::tempdir().expect("tempdir");
        let offer_path = dir.path().join("compute-offer.v1.json");
        let (_handle, signal) = ShutdownSignal::pair();

        let mut args = base_args(offer_path.clone());
        args.once = false;
        args.max_ticks = Some(2);
        args.interval_secs = 1;

        let summary = execute_serve_loop(&args, &signal).expect("serve 2 ticks");
        assert_eq!(summary.ticks_completed, 2);
        assert_eq!(summary.revision, 2);
        assert!(summary.topology_generation >= 1);

        let parsed: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&offer_path).expect("read")).expect("json");
        assert_eq!(parsed["revision"], 2);
    }

    #[test]
    fn compute_serve_rejects_symlinks_and_invalid_bounds() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (_handle, signal) = ShutdownSignal::pair();

        // Interval bounds and zero max_ticks rejected fail-closed.
        for bad_interval in [0_u64, MAX_SERVE_INTERVAL_SECS + 1] {
            let mut args = base_args(dir.path().join("offer.json"));
            args.interval_secs = bad_interval;
            assert!(execute_serve_loop(&args, &signal).is_err());
        }
        let mut zero_ticks = base_args(dir.path().join("offer.json"));
        zero_ticks.once = false;
        zero_ticks.max_ticks = Some(0);
        assert!(execute_serve_loop(&zero_ticks, &signal).is_err());

        #[cfg(unix)]
        {
            let victim = dir.path().join("victim.json");
            std::fs::write(&victim, b"UNTOUCHED").expect("write victim");
            let sym_offer = dir.path().join("sym-offer.json");
            std::os::unix::fs::symlink(&victim, &sym_offer).expect("symlink offer");
            assert!(execute_serve_loop(&base_args(sym_offer), &signal).is_err());
            assert_eq!(std::fs::read(&victim).expect("victim"), b"UNTOUCHED");

            let real_dir = dir.path().join("real");
            std::fs::create_dir_all(&real_dir).expect("create real");
            let sym_dir = dir.path().join("symdir");
            std::os::unix::fs::symlink(&real_dir, &sym_dir).expect("symlink dir");
            assert!(execute_serve_loop(&base_args(sym_dir.join("offer.json")), &signal).is_err());
            assert!(!real_dir.join("offer.json").exists());
        }
    }
}
