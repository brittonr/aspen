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

pub use episode::run_service_supervision_suite;
pub use episode::run_service_supervision_suite_value;
pub use intake::parse_service_owned_state;
pub use intake::parse_service_supervision_suite;
pub use intake::service_owned_state_value;
pub use intake::service_supervision_suite_value;
pub use review::gate_service_supervision_report;
pub use review::parse_service_supervision_gate_receipt;
pub use review::parse_service_supervision_report;
pub use review::replay_service_supervision_report;
pub use review::service_supervision_report_value;
pub use review::service_supervision_summary;
pub use sample::supervision_fixture_suite_value;
pub use types::ReportValueInput;
pub use types::ServiceOwnedState;
pub use types::ServiceOwnedStateInput;
pub use types::ServiceSupervisionEvidenceInput;
pub use types::ServiceSupervisionGate;
pub use types::ServiceSupervisionGateReceipt;
pub use types::ServiceSupervisionReplay;
pub use types::ServiceSupervisionRun;
pub use types::ServiceSupervisionSuite;
pub use types::ServiceSupervisionSuiteInput;

#[cfg(test)]
mod tests;
