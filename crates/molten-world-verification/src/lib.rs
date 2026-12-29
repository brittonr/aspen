//! World crash-restart fault conformance and structural benchmark shells.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

pub mod shadow_upgrade_gate;
pub mod world_benchmark;
pub mod world_faults;
