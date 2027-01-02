//! Event-driven [`ServeLoopController`] orchestration, tick outcomes, and telemetry emission.

use crate::observability::TelemetrySink;

/// Outcome of one event-driven serve tick.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[octet::sealed_enum]
pub enum ServeTickOutcome {
    /// One or more queued events were processed; loop continues immediately without idle sleep.
    WorkDone { processed: u64 },
    /// No pending work; loop yields via `shutdown.wait_timeout(idle_backoff)`.
    Idle,
    /// Handler observed an explicit stop marker or stop command and requests clean exit.
    StopRequested,
}

/// Why [`ServeLoopController::run`] exited.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub enum ServeExitReason {
    ShutdownSignal,
    TickStopRequested,
    MaxTicksReached,
}

/// Configuration for [`ServeLoopController`].
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct ServeLoopConfig {
    pub mode: super::ServeLoopMode,
    pub idle_backoff: std::time::Duration,
    pub wal_check_enabled: bool,
}

impl Default for ServeLoopConfig {
    fn default() -> Self {
        Self {
            mode: super::ServeLoopMode::Continuous,
            idle_backoff: super::DEFAULT_IDLE_BACKOFF,
            wal_check_enabled: true,
        }
    }
}

/// Summary returned when [`ServeLoopController::run`] exits cleanly.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct ServeLoopSummary {
    pub mode: super::ServeLoopMode,
    pub ticks_executed: u64,
    pub total_processed: u64,
    pub exit_reason: ServeExitReason,
    pub wal_status: super::WalRecoveryStatus,
}

/// Event-driven serve loop controller supporting [`super::ServeLoopMode::Continuous`] and
/// deterministic [`super::ServeLoopMode::MaxTicks`], with startup WAL check and structured
/// telemetry emission.
pub struct ServeLoopController<'a> {
    config: ServeLoopConfig,
    shutdown: super::ShutdownSignal,
    sink: &'a dyn TelemetrySink,
}

impl<'a> ServeLoopController<'a> {
    /// Construct a new [`ServeLoopController`].
    #[must_use]
    pub fn new(config: ServeLoopConfig, shutdown: super::ShutdownSignal, sink: &'a dyn TelemetrySink) -> Self {
        Self { config, shutdown, sink }
    }

    /// Run the WAL recovery pre-check and event-driven serve loop until graceful shutdown, explicit
    /// stop request, or (in `MaxTicks` mode) tick bound exhaustion.
    ///
    /// # Errors
    /// Returns [`crate::error::Failure`] if `MaxTicks(0)` is requested, if WAL recovery detects
    /// corruption, or if `on_tick` returns an unrecoverable error.
    pub fn run<W, F>(&self, wal_check: W, on_tick: F) -> crate::error::Result<ServeLoopSummary>
    where
        W: FnOnce() -> crate::error::Result<super::WalRecoveryStatus>,
        F: FnMut(u64) -> crate::error::Result<ServeTickOutcome>,
    {
        if matches!(self.config.mode, super::ServeLoopMode::MaxTicks(0)) {
            return Err(crate::error::Failure::invalid_harness("ServeLoopMode::MaxTicks requires a limit >= 1"));
        }
        let wal_status = self.verify_wal_on_startup(wal_check)?;
        let mode_label = match self.config.mode {
            super::ServeLoopMode::Continuous => String::from("continuous"),
            super::ServeLoopMode::MaxTicks(limit) => format!("max_ticks:{limit}"),
        };
        self.sink
            .emit(
                &crate::observability::TelemetryEvent::new(
                    0,
                    crate::observability::TelemetryLevel::Info,
                    "serve-loop",
                    "serve_started",
                )
                .with_field("mode", mode_label),
            )
            .map_err(crate::error::Failure::from)?;

        let (ticks_executed, total_processed, exit_reason) = self.drive_tick_loop(on_tick)?;

        self.sink
            .emit(
                &crate::observability::TelemetryEvent::new(
                    ticks_executed,
                    crate::observability::TelemetryLevel::Info,
                    "serve-loop",
                    "serve_exited",
                )
                .with_field("ticks", ticks_executed.to_string())
                .with_field("processed", total_processed.to_string())
                .with_field("exit_reason", format!("{exit_reason:?}")),
            )
            .map_err(crate::error::Failure::from)?;

        debug_assert!(!matches!(self.config.mode, super::ServeLoopMode::MaxTicks(0)));
        debug_assert!(!matches!(wal_status, super::WalRecoveryStatus::Corrupted { .. }));
        Ok(ServeLoopSummary {
            mode: self.config.mode,
            ticks_executed,
            total_processed,
            exit_reason,
            wal_status,
        })
    }

    fn verify_wal_on_startup<W>(&self, wal_check: W) -> crate::error::Result<super::WalRecoveryStatus>
    where W: FnOnce() -> crate::error::Result<super::WalRecoveryStatus> {
        if !self.config.wal_check_enabled {
            return Ok(super::WalRecoveryStatus::Clean { verified_entries: 0 });
        }
        let status = wal_check()?;
        if let super::WalRecoveryStatus::Corrupted { ref detail } = status {
            let emit_note = match self.sink.emit(
                &crate::observability::TelemetryEvent::new(
                    0,
                    crate::observability::TelemetryLevel::Error,
                    "serve-loop",
                    "wal_corrupted",
                )
                .with_field("detail", detail.clone()),
            ) {
                Ok(()) => String::new(),
                Err(emit_err) => format!(" (telemetry emit failed: {emit_err})"),
            };
            return Err(crate::error::Failure::invalid_harness(format!(
                "refusing to start serve loop with corrupted WAL: {detail}{emit_note}"
            )));
        }
        self.sink
            .emit(
                &crate::observability::TelemetryEvent::new(
                    0,
                    crate::observability::TelemetryLevel::Info,
                    "serve-loop",
                    "wal_verified",
                )
                .with_field("status", format!("{status:?}")),
            )
            .map_err(crate::error::Failure::from)?;
        debug_assert!(self.config.wal_check_enabled);
        debug_assert!(!matches!(status, super::WalRecoveryStatus::Corrupted { .. }));
        Ok(status)
    }

    fn drive_tick_loop<F>(&self, mut on_tick: F) -> crate::error::Result<(u64, u64, ServeExitReason)>
    where F: FnMut(u64) -> crate::error::Result<ServeTickOutcome> {
        let mut ticks_executed = 0_u64;
        let mut total_processed = 0_u64;
        let exit_reason = loop {
            if self.shutdown.is_triggered() {
                break ServeExitReason::ShutdownSignal;
            }
            if let super::ServeLoopMode::MaxTicks(limit) = self.config.mode
                && ticks_executed >= limit
            {
                break ServeExitReason::MaxTicksReached;
            }
            let next_tick = ticks_executed.saturating_add(1);
            let outcome = match on_tick(next_tick) {
                Ok(outcome) => outcome,
                Err(error) => return Err(self.emit_tick_failed(next_tick, error)),
            };
            ticks_executed = next_tick;
            match outcome {
                ServeTickOutcome::WorkDone { processed } => {
                    total_processed = total_processed.saturating_add(processed);
                }
                ServeTickOutcome::StopRequested => break ServeExitReason::TickStopRequested,
                ServeTickOutcome::Idle => {
                    if let super::ServeLoopMode::MaxTicks(limit) = self.config.mode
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
        debug_assert!(match self.config.mode {
            super::ServeLoopMode::Continuous => true,
            super::ServeLoopMode::MaxTicks(limit) => ticks_executed <= limit,
        });
        debug_assert!(
            exit_reason != ServeExitReason::MaxTicksReached
                || matches!(self.config.mode, super::ServeLoopMode::MaxTicks(_))
        );
        Ok((ticks_executed, total_processed, exit_reason))
    }

    fn emit_tick_failed(&self, tick: u64, error: crate::error::Failure) -> crate::error::Failure {
        if let Err(emit_err) = self.sink.emit(
            &crate::observability::TelemetryEvent::new(
                tick,
                crate::observability::TelemetryLevel::Error,
                "serve-loop",
                "tick_failed",
            )
            .with_field("error", error.to_string()),
        ) {
            return attach_telemetry_error(error, &emit_err);
        }
        error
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
        W: FnOnce() -> crate::error::Result<super::WalRecoveryStatus>,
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

fn attach_telemetry_error(primary: crate::error::Failure, emit_err: &std::io::Error) -> crate::error::Failure {
    match primary {
        crate::error::Failure::Classified { class, message } => {
            crate::error::Failure::classified(class, format!("{message}; telemetry emit failed: {emit_err}"))
        }
        other => crate::error::Failure::Io(format!("{other}; telemetry emit failed: {emit_err}")),
    }
}
