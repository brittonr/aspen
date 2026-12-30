//! Raft membership preflight/commit receipts, eventual propagation surface validation, node
//! service FSM `IOValue` facade, sans-I/O protocol facade, and schema identity pilot.

#![forbid(unsafe_code)]

pub mod node_service_fsm_core;
pub mod propagation_core;
pub mod raft_membership_core;
pub mod sans_io_protocol_core;
pub mod schema_identity_core_pilot;
