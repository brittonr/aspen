//! Lifecycle transition (`phases`) and proof-trace (`proof_trace_core`) `IOValue` facades over
//! `molten-service-fsm-core` and `molten-evidence-proof-core`.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

pub mod phases;
pub mod proof_trace_core;
