//! The `IOValue` facade of the worker runtime in `molten-service-fsm-core`: every function keeps
//! its shell signature and converts at the boundary. `summary` stays here, because its fallback
//! renders service records as text.

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;
type Result<T, E = crate::failures::Failure> = core::result::Result<T, E>;

pub use molten_service_fsm_core::worker::EvidenceInput;
pub use molten_service_fsm_core::worker::Replay;
pub use molten_service_fsm_core::worker::Suite;

/// The records a suite is built from, as shell values.
pub type SuiteInput = molten_service_fsm_core::worker::SuiteInput<IoValue>;
/// A suite run, or a parsed run report, with shell values.
pub type Run = molten_service_fsm_core::worker::Run<IoValue>;

fn kernel<T>(result: molten_service_fsm_core::denial::Result<T>) -> Result<T> {
    result.map_err(crate::failures::Failure::from_kernel)
}

fn packed(value: &IoValue) -> Result<PackedValue> {
    crate::codec::packed_from_iovalue(value)
}

fn packed_all(values: &[IoValue]) -> Result<Vec<PackedValue>> {
    values.iter().map(packed).collect()
}

fn shell_value(value: &PackedValue) -> Result<IoValue> {
    crate::codec::iovalue_from_packed(value)
}

fn shell_run(run: molten_service_fsm_core::worker::Run) -> Result<Run> {
    run.try_map_values(|value| shell_value(&value))
}

pub fn suite_value(input: &SuiteInput) -> Result<IoValue> {
    let input = molten_service_fsm_core::worker::SuiteInput {
        manifests: packed_all(&input.manifests)?,
        demands: packed_all(&input.demands)?,
        statuses: packed_all(&input.statuses)?,
        evidence: input.evidence.clone(),
    };
    shell_value(&kernel(molten_service_fsm_core::worker::suite_value(&input))?)
}

pub fn parse_suite(value: &IoValue) -> Result<Suite> {
    kernel(molten_service_fsm_core::worker::parse_suite(&packed(value)?))
}

// r[impl molten.sam_service_supervision.spec.demand_start]
// r[impl molten.sam_service_demand_runtime.spec.admitted_demand_start]
pub fn run_suite_value(value: &IoValue) -> Result<Run> {
    shell_run(kernel(molten_service_fsm_core::worker::run_suite_value(&packed(value)?))?)
}

pub fn run_suite(suite: &Suite) -> Result<Run> {
    shell_run(kernel(molten_service_fsm_core::worker::run_suite(suite))?)
}

pub fn replay_report(value: &IoValue) -> Result<Replay> {
    kernel(molten_service_fsm_core::worker::replay_report(&packed(value)?))
}

pub fn parse_report(value: &IoValue) -> Result<Run> {
    shell_run(kernel(molten_service_fsm_core::worker::parse_report(&packed(value)?))?)
}

/// The one-line summary of a run report, a suite, or any other service record.
pub fn summary(value: &IoValue) -> Result<String> {
    match molten_service_fsm_core::worker::runtime_summary(&packed(value)?) {
        Some(summary) => Ok(summary),
        None => crate::registry::service_summary(value),
    }
}

pub fn two_service_suite_value() -> Result<IoValue> {
    shell_value(&kernel(molten_service_fsm_core::worker::two_service_suite_value())?)
}

#[cfg(test)]
#[path = "runtime/parity.rs"]
mod parity;
#[cfg(test)]
#[path = "runtime/tests.rs"]
mod tests;
