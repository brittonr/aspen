//! World branch-head claims, detached Artifact Auth verification, and atomic local Redb storage.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "the world-head shell visibly composes canonical records, crypto adapters, ports, and durable storage"
    )
)]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "world-head protocol names remain explicit at the product boundary"
    )
)]

mod ports;
mod records;
mod service;
mod signing;
pub mod store;

pub use ports::*;
pub use records::*;
pub use service::*;
pub use signing::*;
pub use store::*;

#[cfg(test)]
mod tests;
