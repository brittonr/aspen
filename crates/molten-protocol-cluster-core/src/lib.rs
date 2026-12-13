//! Raft membership preflight/commit receipts, eventual propagation surface validation, node
//! service FSM `IOValue` facade, sans-I/O protocol facade, and schema identity pilot.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

pub(crate) mod bounded {
    pub(crate) use molten_preserves_core::bounded::VecSink;
}

pub mod node_service_fsm_core;
pub mod propagation_core;
pub mod raft_membership_core;
pub mod sans_io_protocol_core;
pub mod schema_identity_core_pilot;
