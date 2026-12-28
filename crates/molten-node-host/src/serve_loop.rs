//! Continuous event-driven serve loop controller with graceful shutdown signaling and pre-serve
//! WAL recovery verification.
//!
//! Production systemd units run under [`ServeLoopMode::Continuous`] so they never restart due to
//! `--max-ticks` exhaustion; [`ServeLoopMode::MaxTicks`] is retained strictly for deterministic
//! tests and backwards compatibility.

use std::time::Duration;

mod controller;
mod shutdown;
mod wal;

#[cfg(test)]
mod tests;

pub use controller::ServeExitReason;
pub use controller::ServeLoopConfig;
pub use controller::ServeLoopController;
pub use controller::ServeLoopSummary;
pub use controller::ServeTickOutcome;
pub use shutdown::ServeLoopMode;
pub use shutdown::ShutdownHandle;
pub use shutdown::ShutdownSignal;
pub use wal::WalRecoveryStatus;
pub use wal::verify_state_root_wal;

/// Maximum WAL size scanned during startup verification (16 MiB).
pub const MAX_WAL_VERIFY_BYTES: u64 = crate::node_state::MAX_NODE_STATE_FILE_BYTES;
/// Default idle poll backoff when a tick performs no work in continuous mode.
pub const DEFAULT_IDLE_BACKOFF: Duration = Duration::from_millis(50);
