//! World crash-restart fault conformance and structural benchmark shells.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

mod canary;

pub mod shadow_upgrade_gate {
    pub use crate::canary::*;
}
pub mod world_benchmark;
pub mod world_faults;
