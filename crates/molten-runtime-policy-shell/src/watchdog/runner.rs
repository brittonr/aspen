use super::*;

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

pub fn supervision_fixture_suite_value() -> Result<IoValue> {
    to_iovalue(&kernel(molten_service_fsm_core::watchdog::supervision_fixture_suite_value())?)
}
