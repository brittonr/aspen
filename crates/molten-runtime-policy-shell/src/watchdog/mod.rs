//! Service supervision: the `IOValue` facade over `molten_service_fsm_core::watchdog`.
//!
//! The kernel owns the suite, owned-state, run, report, replay and gate logic on `PackedValue`;
//! these wrappers keep the shell's `IOValue` signatures and map kernel denials back to the exact
//! `Failure` the shell returned before the extraction.

pub use molten_service_fsm_core::watchdog::OwnedState;
pub use molten_service_fsm_core::watchdog::OwnedStateInput;
pub use molten_service_fsm_core::watchdog::ReportValueInput;
pub use molten_service_fsm_core::watchdog::SupervisionEvidenceInput;
pub use molten_service_fsm_core::watchdog::SupervisionGate;
pub use molten_service_fsm_core::watchdog::SupervisionGateReceipt;
pub use molten_service_fsm_core::watchdog::SupervisionReplay;
pub use molten_service_fsm_core::watchdog::SupervisionRun;
pub use molten_service_fsm_core::watchdog::SupervisionSuite;
pub use molten_service_fsm_core::watchdog::SupervisionSuiteInput;

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;
type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;

fn kernel<T>(result: molten_service_fsm_core::denial::Result<T>) -> Result<T> {
    result.map_err(molten_node_host::error::Failure::from_kernel)
}

fn packed(value: &IoValue) -> Result<PackedValue> {
    molten_preserves_shell::packed_from_iovalue(value)
}

fn to_iovalue(value: &PackedValue) -> Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(value)
}

pub fn owned_state_value(input: &OwnedStateInput) -> Result<IoValue> {
    to_iovalue(&kernel(molten_service_fsm_core::watchdog::owned_state_value(input))?)
}

pub fn parse_owned_state(value: &IoValue) -> Result<OwnedState> {
    kernel(molten_service_fsm_core::watchdog::parse_owned_state(&packed(value)?))
}

pub fn supervision_suite_value(input: &SupervisionSuiteInput) -> Result<IoValue> {
    to_iovalue(&kernel(molten_service_fsm_core::watchdog::supervision_suite_value(input))?)
}

pub fn parse_supervision_suite(value: &IoValue) -> Result<SupervisionSuite> {
    kernel(molten_service_fsm_core::watchdog::parse_supervision_suite(&packed(value)?))
}

pub fn run_supervision_suite_value(value: &IoValue) -> Result<SupervisionRun> {
    kernel(molten_service_fsm_core::watchdog::run_supervision_suite_value(&packed(value)?))
}

pub fn run_supervision_suite(suite: &SupervisionSuite) -> Result<SupervisionRun> {
    kernel(molten_service_fsm_core::watchdog::run_supervision_suite(suite))
}

pub fn replay_supervision_report(value: &IoValue) -> Result<SupervisionReplay> {
    kernel(molten_service_fsm_core::watchdog::replay_supervision_report(&packed(value)?))
}

pub fn gate_supervision_report(value: &IoValue) -> Result<SupervisionGate> {
    kernel(molten_service_fsm_core::watchdog::gate_supervision_report(&packed(value)?))
}

pub fn parse_supervision_gate_receipt(value: &IoValue) -> Result<SupervisionGateReceipt> {
    kernel(molten_service_fsm_core::watchdog::parse_supervision_gate_receipt(&packed(value)?))
}

pub fn parse_supervision_report(value: &IoValue) -> Result<SupervisionRun> {
    kernel(molten_service_fsm_core::watchdog::parse_supervision_report(&packed(value)?))
}

pub fn supervision_summary(value: &IoValue) -> Result<String> {
    kernel(molten_service_fsm_core::watchdog::supervision_summary(&packed(value)?))
}

pub fn supervision_report_value(input: ReportValueInput<'_>) -> Result<IoValue> {
    to_iovalue(&kernel(molten_service_fsm_core::watchdog::supervision_report_value(input))?)
}

pub fn supervision_fixture_suite_value() -> Result<IoValue> {
    to_iovalue(&kernel(molten_service_fsm_core::watchdog::supervision_fixture_suite_value())?)
}

#[cfg(test)]
mod tests;
