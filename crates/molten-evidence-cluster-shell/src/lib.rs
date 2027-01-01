//! Signed evidence receipts and keyrings, deterministic drift comparison receipts, cluster
//! planning and lifecycle receipts, requirement traceability and proof composition, and
//! live-binding adoption artifacts.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

pub(crate) mod bounded {
    pub(crate) use molten_preserves_core::bounded::VecSink;

    pub(crate) fn push<T>(
        values: &mut impl VecSink<T>,
        value: T,
        maximum: usize,
        label: &str,
    ) -> molten_node_host::error::Result<()> {
        Ok(molten_preserves_core::bounded::push(values, value, maximum, label)?)
    }
}

mod attestation;

pub mod cluster;
pub mod drift_core;
pub mod live_binding_adoption;
pub mod proofs;
pub mod trace_core;
pub mod world_mesh_proof {
    pub use crate::attestation::*;
}
