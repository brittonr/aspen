//! Canonical bounded-execution fabric port and adapters.

#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]
#![register_tool(tigerstyle)]

mod canonical;
#[path = "cluster_router/mod.rs"]
mod dispatch;
mod handle;
mod live;
mod mechanics;
mod ports;
mod simulation;

pub mod cluster_router {
    pub use crate::dispatch::*;
}

#[cfg(test)]
mod tests;

pub use canonical::*;
pub use dispatch::*;
pub use live::*;
pub use molten_core::fabric_execution::*;
pub use ports::*;
pub use simulation::*;
