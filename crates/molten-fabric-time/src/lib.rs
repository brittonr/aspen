//! Fabric time, bounded runnable scheduler, reservation, entropy adapters, and canonical evidence
//! shells over `molten_core::fabric_time`.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::module_file_count,
        reason = "time separates capacity, core projection, ports, shells, mechanisms, fixtures, and tests"
    )
)]

pub mod capacity;
pub mod durable_schedule {
    pub use crate::timers::*;
}

mod adapters;
mod canonical;
mod fixture;
mod history;
mod ports;
mod shell;
#[path = "durable_schedule.rs"]
mod timers;

#[cfg(test)]
mod tests;

pub use adapters::*;
pub use canonical::*;
pub use fixture::*;
pub use history::*;
pub use molten_core::fabric_time::*;
pub use ports::*;
pub use shell::*;
pub use timers::*;
