use super::*;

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
