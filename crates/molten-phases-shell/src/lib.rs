//! Lifecycle transition (`phases`) and proof-trace (`proof_trace_core`) `IOValue` facades over
//! `molten-service-fsm-core` and `molten-evidence-proof-core`.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

pub mod phases;
pub mod proof_trace_core;
