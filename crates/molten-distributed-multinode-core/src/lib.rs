//! Federation discovery hints, deterministic remote traversal planning and external digest
//! mapping, distributed simulation and promotion evaluation, and multi-node scenario/quorum
//! receipts.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

mod adversary;
pub mod chaos_harness {
    pub use crate::adversary::*;
}
pub mod distributed_core;
pub mod federation_hints;
pub mod multinode_core;
pub mod remote_traversal {
    pub use crate::walk::*;
}
#[path = "remote_traversal/mod.rs"]
mod walk;
