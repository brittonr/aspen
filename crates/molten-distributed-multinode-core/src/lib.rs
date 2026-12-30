//! Federation discovery hints, deterministic remote traversal planning and external digest
//! mapping, distributed simulation and promotion evaluation, and multi-node scenario/quorum
//! receipts.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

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
