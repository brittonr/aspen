//! World branch-head claims, detached Artifact Auth verification, and atomic local Redb storage.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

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
