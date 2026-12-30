#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "replication boundary names stay explicit when imported by product adapters"
    )
)]

mod conformance;
mod contract;
mod coordinator;
mod erasure;
mod live_mesh;
mod multiprocess;
mod records;
mod service;

pub use conformance::*;
pub use contract::*;
pub use coordinator::*;
pub use erasure::*;
pub use live_mesh::*;
pub use multiprocess::*;
pub use records::*;
pub use service::*;

#[cfg(test)]
mod tests;
