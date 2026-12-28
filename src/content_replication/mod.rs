#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "replication boundary names stay explicit when imported by product adapters"
    )
)]

mod conformance;
mod coordinator;
mod erasure;
mod live_mesh;
mod model;
mod multiprocess;
mod operator;
mod ports;
mod records;
mod service;

pub use conformance::*;
pub use coordinator::*;
pub use erasure::*;
pub use live_mesh::*;
pub use model::*;
pub use multiprocess::*;
pub use operator::*;
pub use ports::*;
pub use records::*;
pub use service::*;

#[cfg(test)]
mod tests;
