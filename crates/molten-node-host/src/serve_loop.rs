//! Continuous event-driven serve loop controller with graceful shutdown signaling and pre-serve
//! WAL recovery verification.
//!
//! Production systemd units run under [`ServeLoopMode::Continuous`] so they never restart due to
//! `--max-ticks` exhaustion; [`ServeLoopMode::MaxTicks`] is retained strictly for deterministic
//! tests and backwards compatibility.

#[path = "serve_loop/controller.rs"]
mod driver;
#[path = "serve_loop/shutdown.rs"]
mod halt;
#[path = "serve_loop/wal.rs"]
mod journal;

#[cfg(test)]
#[path = "serve_loop/tests.rs"]
mod tests;

pub use driver::ServeExitReason;
pub use driver::ServeLoopConfig;
pub use driver::ServeLoopController;
pub use driver::ServeLoopSummary;
pub use driver::ServeTickOutcome;
pub use halt::ServeLoopMode;
pub use halt::ShutdownHandle;
pub use halt::ShutdownSignal;
pub use journal::WalRecoveryStatus;
pub use journal::verify_state_root_wal;

/// Maximum WAL size scanned during startup verification (16 MiB).
pub const MAX_WAL_VERIFY_BYTES: u64 = crate::node_state::MAX_NODE_STATE_FILE_BYTES;
/// Default idle poll backoff when a tick performs no work in continuous mode.
pub const DEFAULT_IDLE_BACKOFF: std::time::Duration = std::time::Duration::from_millis(50);
