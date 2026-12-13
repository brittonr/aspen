//! Service supervision: the `IOValue` facade over `molten_service_fsm_core::watchdog`.
//!
//! The kernel owns the suite, owned-state, run, report, replay and gate logic on `PackedValue`;
//! these wrappers keep the shell's `IOValue` signatures and map kernel denials back to the exact
//! `Failure` the shell returned before the extraction.

pub use molten_service_fsm_core::watchdog::ReportValueInput;
pub use molten_service_fsm_core::watchdog::ServiceOwnedState;
pub use molten_service_fsm_core::watchdog::ServiceOwnedStateInput;
pub use molten_service_fsm_core::watchdog::ServiceSupervisionEvidenceInput;
pub use molten_service_fsm_core::watchdog::ServiceSupervisionGate;
pub use molten_service_fsm_core::watchdog::ServiceSupervisionGateReceipt;
pub use molten_service_fsm_core::watchdog::ServiceSupervisionReplay;
pub use molten_service_fsm_core::watchdog::ServiceSupervisionRun;
pub use molten_service_fsm_core::watchdog::ServiceSupervisionSuite;
pub use molten_service_fsm_core::watchdog::ServiceSupervisionSuiteInput;

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;
type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;

fn kernel<T>(result: molten_service_fsm_core::denial::Result<T>) -> Result<T> {
    result.map_err(molten_node_host::error::Failure::from_kernel)
}

fn packed(value: &IoValue) -> Result<PackedValue> {
    molten_preserves_shell::packed_from_iovalue(value)
}

fn shell_value(value: &PackedValue) -> Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(value)
}

pub fn service_owned_state_value(input: &ServiceOwnedStateInput) -> Result<IoValue> {
    shell_value(&kernel(molten_service_fsm_core::watchdog::service_owned_state_value(input))?)
}

pub fn parse_service_owned_state(value: &IoValue) -> Result<ServiceOwnedState> {
    kernel(molten_service_fsm_core::watchdog::parse_service_owned_state(&packed(value)?))
}

pub fn service_supervision_suite_value(input: &ServiceSupervisionSuiteInput) -> Result<IoValue> {
    shell_value(&kernel(molten_service_fsm_core::watchdog::service_supervision_suite_value(input))?)
}

pub fn parse_service_supervision_suite(value: &IoValue) -> Result<ServiceSupervisionSuite> {
    kernel(molten_service_fsm_core::watchdog::parse_service_supervision_suite(&packed(value)?))
}

pub fn run_service_supervision_suite_value(value: &IoValue) -> Result<ServiceSupervisionRun> {
    kernel(molten_service_fsm_core::watchdog::run_service_supervision_suite_value(&packed(value)?))
}

pub fn run_service_supervision_suite(suite: &ServiceSupervisionSuite) -> Result<ServiceSupervisionRun> {
    kernel(molten_service_fsm_core::watchdog::run_service_supervision_suite(suite))
}

pub fn replay_service_supervision_report(value: &IoValue) -> Result<ServiceSupervisionReplay> {
    kernel(molten_service_fsm_core::watchdog::replay_service_supervision_report(&packed(value)?))
}

pub fn gate_service_supervision_report(value: &IoValue) -> Result<ServiceSupervisionGate> {
    kernel(molten_service_fsm_core::watchdog::gate_service_supervision_report(&packed(value)?))
}

pub fn parse_service_supervision_gate_receipt(value: &IoValue) -> Result<ServiceSupervisionGateReceipt> {
    kernel(molten_service_fsm_core::watchdog::parse_service_supervision_gate_receipt(&packed(value)?))
}

pub fn parse_service_supervision_report(value: &IoValue) -> Result<ServiceSupervisionRun> {
    kernel(molten_service_fsm_core::watchdog::parse_service_supervision_report(&packed(value)?))
}

pub fn service_supervision_summary(value: &IoValue) -> Result<String> {
    kernel(molten_service_fsm_core::watchdog::service_supervision_summary(&packed(value)?))
}

pub fn service_supervision_report_value(input: ReportValueInput<'_>) -> Result<IoValue> {
    shell_value(&kernel(molten_service_fsm_core::watchdog::service_supervision_report_value(input))?)
}

pub fn supervision_fixture_suite_value() -> Result<IoValue> {
    shell_value(&kernel(molten_service_fsm_core::watchdog::supervision_fixture_suite_value())?)
}

#[cfg(test)]
mod tests;
