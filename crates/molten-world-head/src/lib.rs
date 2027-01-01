//! World branch-head claims, detached Artifact Auth verification, and atomic local Redb storage.

#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]
#![register_tool(tigerstyle)]
#![allow(
    tigerstyle::path_segment_repetition,
    reason = "world-head protocol names remain explicit at the product boundary"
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
