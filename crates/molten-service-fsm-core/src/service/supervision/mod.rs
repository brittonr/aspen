//! Logical service supervision: links, monitors, bounded restart, owned-state cleanup, and the
//! supervision report, replay and gate receipt.
//!
//! A run is a pure function of its suite: one failure marker, the failure status and lifecycle
//! receipt, one notification per monitor in monitor-ref order, the restart decision, a restart
//! demand when it passes, and owned-state cleanup with retention input when it does not. Records
//! are canonical `PackedValue`s whose identities match the shell's before extraction.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod codec;
mod episode;
mod intake;
mod recovery;
mod review;
mod sample;
mod types;

pub use episode::run_supervision_suite;
pub use episode::run_supervision_suite_value;
pub use intake::owned_state_value;
pub use intake::parse_owned_state;
pub use intake::parse_supervision_suite;
pub use intake::supervision_suite_value;
pub use review::gate_supervision_report;
pub use review::parse_supervision_gate_receipt;
pub use review::parse_supervision_report;
pub use review::replay_supervision_report;
pub use review::supervision_report_value;
pub use review::supervision_summary;
pub use sample::supervision_fixture_suite_value;
pub use types::OwnedState;
pub use types::OwnedStateInput;
pub use types::ReportValueInput;
pub use types::SupervisionEvidenceInput;
pub use types::SupervisionGate;
pub use types::SupervisionGateReceipt;
pub use types::SupervisionReplay;
pub use types::SupervisionRun;
pub use types::SupervisionSuite;
pub use types::SupervisionSuiteInput;

#[cfg(test)]
mod tests;
