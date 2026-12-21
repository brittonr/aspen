//! Continuous event-driven serve loop controller with graceful shutdown signaling and pre-serve
//! WAL recovery verification.
//!
//! Production systemd units run under [`ServeLoopMode::Continuous`] so they never restart due to
//! `--max-ticks` exhaustion; [`ServeLoopMode::MaxTicks`] is retained strictly for deterministic
//! tests and backwards compatibility.

use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::observability::TelemetryEvent;
use crate::observability::TelemetryLevel;
use crate::observability::TelemetrySink;

/// Maximum WAL size scanned during startup verification (16 MiB).
pub const MAX_WAL_VERIFY_BYTES: u64 = crate::node_state::MAX_NODE_STATE_FILE_BYTES;
/// Default idle poll backoff when a tick performs no work in continuous mode.
pub const DEFAULT_IDLE_BACKOFF: Duration = Duration::from_millis(50);

/// Operating mode of [`ServeLoopController`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServeLoopMode {
    /// Production event-driven loop: runs until an explicit graceful shutdown signal or stop
    /// request, never truncating on a tick counter.
    Continuous,
    /// Deterministic bounded mode strictly for tests and backwards compatibility.
    MaxTicks(u64),
}

/// Cooperative handle for requesting graceful shutdown of a running serve loop.
#[derive(Clone, Debug)]
pub struct ShutdownHandle {
    inner: Arc<ShutdownState>,
}

/// Receiver side of a graceful shutdown signal observed by [`ServeLoopController`].
#[derive(Clone, Debug)]
pub struct ShutdownSignal {
    inner: Arc<ShutdownState>,
}

#[derive(Debug)]
struct ShutdownState {
    triggered: AtomicBool,
    mutex: Mutex<bool>,
    condvar: Condvar,
}

impl ShutdownSignal {
    /// Create a linked `(ShutdownHandle, ShutdownSignal)` pair.
    #[must_use]
    pub fn pair() -> (ShutdownHandle, Self) {
        let inner = Arc::new(ShutdownState {
            triggered: AtomicBool::new(false),
            mutex: Mutex::new(false),
            condvar: Condvar::new(),
        });
        (
            ShutdownHandle {
                inner: Arc::clone(&inner),
            },
            Self { inner },
        )
    }

    /// True if graceful shutdown has been requested.
    #[must_use]
    pub fn is_triggered(&self) -> bool {
        self.inner.triggered.load(Ordering::Acquire)
    }

    /// Sleep up to `duration`, waking immediately if shutdown is triggered. Returns `true` if
    /// shutdown was triggered.
    #[must_use]
    pub fn wait_timeout(&self, duration: Duration) -> bool {
        if self.is_triggered() {
            return true;
        }
        let Ok(guard) = self.inner.mutex.lock() else {
            return true;
        };
        if *guard || self.is_triggered() {
            return true;
        }
        let Ok((guard, _timeout)) = self.inner.condvar.wait_timeout(guard, duration) else {
            return true;
        };
        *guard || self.is_triggered()
    }
}

impl ShutdownHandle {
    /// Signal graceful shutdown and wake any idle serve loop immediately.
    pub fn trigger(&self) {
        self.inner.triggered.store(true, Ordering::Release);
        if let Ok(mut guard) = self.inner.mutex.lock() {
            *guard = true;
            self.inner.condvar.notify_all();
        }
    }

    /// True if shutdown has already been triggered.
    #[must_use]
    pub fn is_triggered(&self) -> bool {
        self.inner.triggered.load(Ordering::Acquire)
    }
}

/// Outcome of the pre-serve Write-Ahead Log (WAL) recovery check.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WalRecoveryStatus {
    /// WAL was absent or every record verified cleanly with zero truncation.
    Clean { verified_entries: u64 },
    /// WAL had a clean prefix and a partial tail that was safely recovered.
    Recovered {
        replayed_entries: u64,
        truncated_tail_bytes: u64,
    },
    /// WAL is corrupted and cannot be safely replayed; startup must fail closed.
    Corrupted { detail: String },
}

/// Verify the optional `wal/journal.log` file inside `root` before entering the serve loop.
///
/// Missing WAL files are treated as `WalRecoveryStatus::Clean { verified_entries: 0 }`. Presence of
/// embedded NUL bytes or non-UTF8 corruption returns `WalRecoveryStatus::Corrupted`. A trailing
/// partial line without `\n` is reported as `WalRecoveryStatus::Recovered`.
///
/// # Errors
/// Returns [`crate::error::Failure`] if capability-rooted inspection fails.
pub fn verify_state_root_wal(root: &crate::node_state::DirectoryRoot) -> crate::error::Result<WalRecoveryStatus> {
    let wal_path = crate::node_state::RelativePath::parse("wal/journal.log")?;
    if !root.try_exists(&wal_path)? {
        return Ok(WalRecoveryStatus::Clean { verified_entries: 0 });
    }
    let bytes = root.read(&wal_path, MAX_WAL_VERIFY_BYTES)?;
    if bytes.is_empty() {
        return Ok(WalRecoveryStatus::Clean { verified_entries: 0 });
    }
    if bytes.contains(&0_u8) {
        return Ok(WalRecoveryStatus::Corrupted {
            detail: String::from("wal/journal.log contains embedded NUL bytes"),
        });
    }
    let Ok(text) = core::str::from_utf8(&bytes) else {
        return Ok(WalRecoveryStatus::Corrupted {
            detail: String::from("wal/journal.log is not valid UTF-8"),
        });
    };
    let has_trailing_newline = text.ends_with('\n');
    if has_trailing_newline {
        let verified_entries = text.lines().filter(|line| !line.trim().is_empty()).count() as u64;
        return Ok(WalRecoveryStatus::Clean { verified_entries });
    }
    let (complete_prefix, partial_tail) = match text.rsplit_once('\n') {
        Some((prefix, tail)) => (prefix, tail),
        None => ("", text),
    };
    let replayed_entries = complete_prefix.lines().filter(|line| !line.trim().is_empty()).count() as u64;
    Ok(WalRecoveryStatus::Recovered {
        replayed_entries,
        truncated_tail_bytes: partial_tail.len() as u64,
    })
}

/// Outcome of one event-driven serve tick.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServeTickOutcome {
    /// One or more queued events were processed; loop continues immediately without idle sleep.
    WorkDone { processed: u64 },
    /// No pending work; loop yields via `shutdown.wait_timeout(idle_backoff)`.
    Idle,
    /// Handler observed an explicit stop marker or stop command and requests clean exit.
    StopRequested,
}

/// Why [`ServeLoopController::run`] exited.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServeExitReason {
    ShutdownSignal,
    TickStopRequested,
    MaxTicksReached,
}

/// Configuration for [`ServeLoopController`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServeLoopConfig {
    pub mode: ServeLoopMode,
    pub idle_backoff: Duration,
    pub wal_check_enabled: bool,
}

impl Default for ServeLoopConfig {
    fn default() -> Self {
        Self {
            mode: ServeLoopMode::Continuous,
            idle_backoff: DEFAULT_IDLE_BACKOFF,
            wal_check_enabled: true,
        }
    }
}

/// Summary returned when [`ServeLoopController::run`] exits cleanly.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServeLoopSummary {
    pub mode: ServeLoopMode,
    pub ticks_executed: u64,
    pub total_processed: u64,
    pub exit_reason: ServeExitReason,
    pub wal_status: WalRecoveryStatus,
}

/// Event-driven serve loop controller supporting [`ServeLoopMode::Continuous`] and deterministic
/// [`ServeLoopMode::MaxTicks`], with startup WAL check and structured telemetry emission.
pub struct ServeLoopController<'a> {
    config: ServeLoopConfig,
    shutdown: ShutdownSignal,
    sink: &'a dyn TelemetrySink,
}

impl<'a> ServeLoopController<'a> {
    /// Construct a new [`ServeLoopController`].
    #[must_use]
    pub fn new(config: ServeLoopConfig, shutdown: ShutdownSignal, sink: &'a dyn TelemetrySink) -> Self {
        Self { config, shutdown, sink }
    }

    /// Run the WAL recovery pre-check and event-driven serve loop until graceful shutdown, explicit
    /// stop request, or (in `MaxTicks` mode) tick bound exhaustion.
    ///
    /// # Errors
    /// Returns [`crate::error::Failure`] if `MaxTicks(0)` is requested, if WAL recovery detects
    /// corruption, or if `on_tick` returns an unrecoverable error.
    pub fn run<W, F>(&self, wal_check: W, mut on_tick: F) -> crate::error::Result<ServeLoopSummary>
    where
        W: FnOnce() -> crate::error::Result<WalRecoveryStatus>,
        F: FnMut(u64) -> crate::error::Result<ServeTickOutcome>,
    {
        if matches!(self.config.mode, ServeLoopMode::MaxTicks(0)) {
            return Err(crate::error::Failure::invalid_harness("ServeLoopMode::MaxTicks requires a limit >= 1"));
        }

        let wal_status = if self.config.wal_check_enabled {
            let status = wal_check()?;
            if let WalRecoveryStatus::Corrupted { ref detail } = status {
                let _ = self.sink.emit(
                    &TelemetryEvent::new(0, TelemetryLevel::Error, "serve-loop", "wal_corrupted")
                        .with_field("detail", detail.clone()),
                );
                return Err(crate::error::Failure::invalid_harness(format!(
                    "refusing to start serve loop with corrupted WAL: {detail}"
                )));
            }
            let _ = self.sink.emit(
                &TelemetryEvent::new(0, TelemetryLevel::Info, "serve-loop", "wal_verified")
                    .with_field("status", format!("{status:?}")),
            );
            status
        } else {
            WalRecoveryStatus::Clean { verified_entries: 0 }
        };

        let mode_label = match self.config.mode {
            ServeLoopMode::Continuous => String::from("continuous"),
            ServeLoopMode::MaxTicks(limit) => format!("max_ticks:{limit}"),
        };
        let _ = self.sink.emit(
            &TelemetryEvent::new(0, TelemetryLevel::Info, "serve-loop", "serve_started").with_field("mode", mode_label),
        );

        let mut ticks_executed = 0_u64;
        let mut total_processed = 0_u64;
        let exit_reason = loop {
            if self.shutdown.is_triggered() {
                break ServeExitReason::ShutdownSignal;
            }
            if let ServeLoopMode::MaxTicks(limit) = self.config.mode
                && ticks_executed >= limit
            {
                break ServeExitReason::MaxTicksReached;
            }

            let next_tick = ticks_executed.saturating_add(1);
            let outcome = match on_tick(next_tick) {
                Ok(outcome) => outcome,
                Err(error) => {
                    let _ = self.sink.emit(
                        &TelemetryEvent::new(next_tick, TelemetryLevel::Error, "serve-loop", "tick_failed")
                            .with_field("error", error.to_string()),
                    );
                    return Err(error);
                }
            };
            ticks_executed = next_tick;

            match outcome {
                ServeTickOutcome::WorkDone { processed } => {
                    total_processed = total_processed.saturating_add(processed);
                }
                ServeTickOutcome::StopRequested => {
                    break ServeExitReason::TickStopRequested;
                }
                ServeTickOutcome::Idle => {
                    if let ServeLoopMode::MaxTicks(limit) = self.config.mode
                        && ticks_executed >= limit
                    {
                        break ServeExitReason::MaxTicksReached;
                    }
                    if self.shutdown.wait_timeout(self.config.idle_backoff) {
                        break ServeExitReason::ShutdownSignal;
                    }
                }
            }
        };

        let _ = self.sink.emit(
            &TelemetryEvent::new(ticks_executed, TelemetryLevel::Info, "serve-loop", "serve_exited")
                .with_field("ticks", ticks_executed.to_string())
                .with_field("processed", total_processed.to_string())
                .with_field("exit_reason", format!("{exit_reason:?}")),
        );

        Ok(ServeLoopSummary {
            mode: self.config.mode,
            ticks_executed,
            total_processed,
            exit_reason,
            wal_status,
        })
    }

    /// Run the serve loop while driving a periodic [`crate::compute_agent::ComputeAgent`] offer
    /// publisher (default 2-second cadence) alongside normal node control ticks.
    ///
    /// # Errors
    /// Propagates any WAL verification, compute offer probe, or tick handler failure.
    pub fn run_with_compute_agent<W, C, P, F>(
        &self,
        wal_check: W,
        compute_agent: &mut crate::compute_agent::ComputeAgent,
        mut clock_ms: C,
        mut probe_offer: P,
        mut on_tick: F,
    ) -> crate::error::Result<ServeLoopSummary>
    where
        W: FnOnce() -> crate::error::Result<WalRecoveryStatus>,
        C: FnMut(u64) -> u64,
        P: FnMut(u64) -> crate::error::Result<molten_core::compute_capacity::Offer>,
        F: FnMut(u64) -> crate::error::Result<ServeTickOutcome>,
    {
        self.run(wal_check, |tick| {
            let now_ms = clock_ms(tick);
            let _ = compute_agent.tick_publish(now_ms, self.sink, &mut probe_offer)?;
            on_tick(tick)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observability::BufferedTelemetrySink;

    #[test]
    fn continuous_serve_mode_runs_past_max_ticks_and_exits_cleanly_on_shutdown_signal() {
        let (handle, signal) = ShutdownSignal::pair();
        let sink = BufferedTelemetrySink::new(64);
        let controller = ServeLoopController::new(
            ServeLoopConfig {
                mode: ServeLoopMode::Continuous,
                idle_backoff: Duration::from_millis(5),
                wal_check_enabled: true,
            },
            signal,
            &sink,
        );

        let trigger_handle = handle.clone();
        let summary = controller
            .run(
                || Ok(WalRecoveryStatus::Clean { verified_entries: 4 }),
                |tick| {
                    if tick < 15 {
                        Ok(ServeTickOutcome::WorkDone { processed: 2 })
                    } else {
                        trigger_handle.trigger();
                        Ok(ServeTickOutcome::Idle)
                    }
                },
            )
            .expect("continuous serve run");

        assert_eq!(summary.mode, ServeLoopMode::Continuous);
        assert_eq!(summary.ticks_executed, 15);
        assert_eq!(summary.total_processed, 28);
        assert_eq!(summary.exit_reason, ServeExitReason::ShutdownSignal);
        assert_eq!(summary.wal_status, WalRecoveryStatus::Clean { verified_entries: 4 });
        assert!(sink.snapshot().iter().any(|line| line.contains("\"event\":\"serve_exited\"")));
    }

    #[test]
    fn max_ticks_mode_is_bounded_and_corrupted_wal_fails_closed() {
        let (_handle, signal) = ShutdownSignal::pair();
        let sink = BufferedTelemetrySink::new(32);

        // MaxTicks(0) rejected fail-closed.
        let zero_ctrl = ServeLoopController::new(
            ServeLoopConfig {
                mode: ServeLoopMode::MaxTicks(0),
                idle_backoff: Duration::from_millis(1),
                wal_check_enabled: false,
            },
            signal.clone(),
            &sink,
        );
        assert!(
            zero_ctrl
                .run(|| Ok(WalRecoveryStatus::Clean { verified_entries: 0 }), |_| Ok(ServeTickOutcome::Idle))
                .is_err()
        );

        // Corrupted WAL blocks startup fail-closed.
        let corrupt_ctrl = ServeLoopController::new(
            ServeLoopConfig {
                mode: ServeLoopMode::Continuous,
                idle_backoff: Duration::from_millis(1),
                wal_check_enabled: true,
            },
            signal.clone(),
            &sink,
        );
        assert!(
            corrupt_ctrl
                .run(
                    || Ok(WalRecoveryStatus::Corrupted {
                        detail: String::from("checksum mismatch"),
                    }),
                    |_| Ok(ServeTickOutcome::Idle),
                )
                .is_err()
        );
        assert!(sink.snapshot().iter().any(|line| line.contains("\"event\":\"wal_corrupted\"")));

        // MaxTicks(3) runs exactly 3 ticks.
        let bounded_ctrl = ServeLoopController::new(
            ServeLoopConfig {
                mode: ServeLoopMode::MaxTicks(3),
                idle_backoff: Duration::from_millis(1),
                wal_check_enabled: false,
            },
            signal,
            &sink,
        );
        let summary = bounded_ctrl
            .run(
                || Ok(WalRecoveryStatus::Clean { verified_entries: 0 }),
                |_| Ok(ServeTickOutcome::WorkDone { processed: 1 }),
            )
            .expect("bounded serve");
        assert_eq!(summary.ticks_executed, 3);
        assert_eq!(summary.total_processed, 3);
        assert_eq!(summary.exit_reason, ServeExitReason::MaxTicksReached);
    }

    #[test]
    fn verify_state_root_wal_detects_clean_recovered_and_corrupted_logs() {
        let dir = cap_tempfile::tempdir(cap_tempfile::ambient_authority()).expect("tempdir");
        let root = crate::node_state::DirectoryRoot::from_dir(dir.try_clone().expect("clone dir"));
        root.create_layout().expect("layout");

        // Absent WAL -> Clean(0).
        assert_eq!(verify_state_root_wal(&root).expect("absent wal"), WalRecoveryStatus::Clean { verified_entries: 0 });

        // Well-formed WAL -> Clean(2).
        let wal = crate::node_state::RelativePath::parse("wal/journal.log").expect("rel path");
        root.write(&wal, b"{\"seq\":1}\n{\"seq\":2}\n").expect("write clean wal");
        assert_eq!(verify_state_root_wal(&root).expect("clean wal"), WalRecoveryStatus::Clean { verified_entries: 2 });

        // Partial trailing frame -> Recovered.
        root.write(&wal, b"{\"seq\":1}\n{\"seq\":2").expect("write partial wal");
        assert_eq!(verify_state_root_wal(&root).expect("partial wal"), WalRecoveryStatus::Recovered {
            replayed_entries: 1,
            truncated_tail_bytes: 8,
        });

        // NUL byte corruption -> Corrupted.
        root.write(&wal, b"{\"seq\":1}\n\0bad\n").expect("write corrupt wal");
        assert!(matches!(verify_state_root_wal(&root).expect("corrupt wal"), WalRecoveryStatus::Corrupted { .. }));
    }

    #[test]
    fn serve_loop_drives_periodic_2s_compute_offer_publisher() {
        let (_handle, signal) = ShutdownSignal::pair();
        let sink = BufferedTelemetrySink::new(64);
        let controller = ServeLoopController::new(
            ServeLoopConfig {
                mode: ServeLoopMode::MaxTicks(5),
                idle_backoff: Duration::from_millis(1),
                wal_check_enabled: false,
            },
            signal,
            &sink,
        );
        let mut agent =
            crate::compute_agent::ComputeAgent::new(crate::compute_agent::ComputeAgentConfig::new("aspen1"))
                .expect("agent");
        let mut next_rev = 0_u64;
        let summary = controller
            .run_with_compute_agent(
                || Ok(WalRecoveryStatus::Clean { verified_entries: 0 }),
                &mut agent,
                |tick| tick * 1_000,
                |now_secs| {
                    next_rev += 1;
                    Ok(molten_core::compute_capacity::Offer {
                        schema: String::from(molten_core::compute_capacity::OFFER_SCHEMA),
                        host_id: String::from("aspen1"),
                        host_incarnation: String::from("inc-1"),
                        device_incarnation: String::from("dev-1"),
                        provider_profile_ref: String::from(
                            "blake3:0000000000000000000000000000000000000000000000000000000000000001",
                        ),
                        source_profile_ref: String::from(
                            "blake3:0000000000000000000000000000000000000000000000000000000000000002",
                        ),
                        revision: next_rev,
                        topology_generation: 1,
                        observed_at: now_secs,
                        observation_charge_cursor: None,
                        expires_at: now_secs + 10,
                        health: molten_core::compute_capacity::Health::Healthy,
                        label_authority: molten_core::fabric_membership::LabelAuthority::Measured,
                        compatibility: molten_core::compute_capacity::Compatibility {
                            backend: Some(String::from("rocm-vulkan")),
                            runtime: Some(String::from("linux-native")),
                            architecture: Some(String::from("x86_64-linux")),
                            topology: Some(String::from("strix-halo-unified")),
                            qualification_refs: vec![String::from(
                                "blake3:0000000000000000000000000000000000000000000000000000000000000003",
                            )],
                        },
                        pools: vec![molten_core::compute_capacity::Pool {
                            id: String::from("pool:host-ram"),
                            kind: molten_core::compute_capacity::PoolKind::UnifiedMemoryBytes,
                            authority_id: String::from("authority:aspen1"),
                            total: 128 * 1024 * 1024 * 1024,
                            allocatable: 96 * 1024 * 1024 * 1024,
                            observed_used: Some(16 * 1024 * 1024 * 1024),
                            observed_free: Some(112 * 1024 * 1024 * 1024),
                            is_observation_debited: false,
                        }],
                        views: vec![molten_core::compute_capacity::View {
                            id: String::from("view:host-cpu-ram"),
                            device_id: String::from("host:aspen1"),
                            partition_id: None,
                            granularity: molten_core::compute_capacity::Granularity::Partition,
                            backing_pools: vec![String::from("pool:host-ram")],
                            is_grouping_enforced: true,
                        }],
                    })
                },
                |_| Ok(ServeTickOutcome::WorkDone { processed: 1 }),
            )
            .expect("serve loop with compute");
        assert_eq!(summary.ticks_executed, 5);
        // Ticks at 1000ms, 3000ms, 5000ms publish (3 offers on 2s cadence).
        assert_eq!(agent.metrics().offers_published_total, 3);
        assert_eq!(agent.metrics().last_offer_revision, 3);
    }
}
