//! Service supervision: the `IOValue` facade over `molten_service_fsm_core::watchdog`.
//!
//! The kernel owns the suite, owned-state, run, report, replay and gate logic on `PackedValue`;
//! these wrappers keep the shell's `IOValue` signatures and map kernel denials back to the exact
//! `Failure` the shell returned before the extraction.

mod reports;
mod runner;
mod types;

pub use self::reports::*;
pub use self::runner::*;
pub use self::types::*;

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

#[cfg(test)]
mod tests;
