//! Federation discovery hints, deterministic remote traversal planning and external digest
//! mapping, distributed simulation and promotion evaluation, and multi-node scenario/quorum
//! receipts.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy)]
pub(crate) struct MaxCount(pub(crate) usize);

pub(crate) fn ensure_count_at_most(
    count: usize,
    maximum: MaxCount,
    label: &str,
) -> molten_node_host::error::Result<()> {
    if count <= maximum.0 {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!(
            "{label} count {count} exceeds bound {}",
            maximum.0
        )))
    }
}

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
