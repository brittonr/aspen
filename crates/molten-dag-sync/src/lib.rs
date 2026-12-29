//! Bounded DAG synchronization shell, canonical records, domain projections, and explicit effect
//! ports.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "the DAG-sync shell owns canonical protocol records and later narrow effect adapters"
    )
)]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "DAG-sync protocol names remain explicit at the product boundary"
    )
)]

mod conformance;
mod domain;
mod ports;
mod records;
mod service;
mod status;
pub mod world_mesh;

pub use conformance::*;
pub use domain::*;
pub use ports::*;
pub use records::*;
pub use service::*;
pub use status::*;
pub use world_mesh::*;

#[cfg(test)]
mod tests;
