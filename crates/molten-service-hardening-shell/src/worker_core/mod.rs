//! The `IOValue` facade of the worker runtime in `molten-service-fsm-core`: every function keeps
//! its shell signature and converts at the boundary. `summary` stays here, because its fallback
//! renders service records as text.

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;
type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;

mod types {
    pub use molten_service_fsm_core::worker::EvidenceInput;
    pub use molten_service_fsm_core::worker::Replay;
    pub use molten_service_fsm_core::worker::Suite;

    use super::*;

    /// The records a suite is built from, as shell values.
    pub type SuiteInput = molten_service_fsm_core::worker::SuiteInput<IoValue>;
    /// A suite run, or a parsed run report, with shell values.
    pub type Run = molten_service_fsm_core::worker::Run<IoValue>;
}

pub use self::types::*;

fn kernel<T>(result: molten_service_fsm_core::denial::Result<T>) -> Result<T> {
    result.map_err(molten_node_host::error::Failure::from_kernel)
}

fn packed(value: &IoValue) -> Result<PackedValue> {
    molten_preserves_shell::packed_from_iovalue(value)
}

fn packed_all(values: &[IoValue]) -> Result<Vec<PackedValue>> {
    values.iter().map(packed).collect()
}

fn boundary_value(value: &PackedValue) -> Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(value)
}

fn boundary_run(run: molten_service_fsm_core::worker::Run) -> Result<Run> {
    run.try_map_values(|value| boundary_value(&value))
}

pub fn suite_value(input: &SuiteInput) -> Result<IoValue> {
    let input = molten_service_fsm_core::worker::SuiteInput {
        manifests: packed_all(&input.manifests)?,
        demands: packed_all(&input.demands)?,
        statuses: packed_all(&input.statuses)?,
        evidence: input.evidence.clone(),
    };
    boundary_value(&kernel(molten_service_fsm_core::worker::suite_value(&input))?)
}

pub fn parse_suite(value: &IoValue) -> Result<Suite> {
    kernel(molten_service_fsm_core::worker::parse_suite(&packed(value)?))
}

// r[impl molten.sam_service_supervision.spec.demand_start]
// r[impl molten.sam_service_demand_runtime.spec.admitted_demand_start]
pub fn run_suite_value(value: &IoValue) -> Result<Run> {
    boundary_run(kernel(molten_service_fsm_core::worker::run_suite_value(&packed(value)?))?)
}

pub fn run_suite(suite: &Suite) -> Result<Run> {
    boundary_run(kernel(molten_service_fsm_core::worker::run_suite(suite))?)
}

pub fn replay_report(value: &IoValue) -> Result<Replay> {
    kernel(molten_service_fsm_core::worker::replay_report(&packed(value)?))
}

pub fn parse_report(value: &IoValue) -> Result<Run> {
    boundary_run(kernel(molten_service_fsm_core::worker::parse_report(&packed(value)?))?)
}

/// The one-line summary of a run report, a suite, or any other service record.
pub fn summary(value: &IoValue) -> Result<String> {
    match molten_service_fsm_core::worker::runtime_summary(&packed(value)?) {
        Some(summary) => Ok(summary),
        None => crate::registry::unit_summary(value),
    }
}

pub fn two_unit_suite_value() -> Result<IoValue> {
    boundary_value(&kernel(molten_service_fsm_core::worker::two_unit_suite_value())?)
}

#[cfg(test)]
mod parity;
#[cfg(test)]
mod tests;
