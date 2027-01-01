//! World crash-restart fault conformance and structural benchmark shells.

#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]
#![register_tool(tigerstyle)]

mod canary;

pub mod shadow_upgrade_gate {
    pub use crate::canary::*;
}
pub mod world_benchmark;
pub mod world_faults;
