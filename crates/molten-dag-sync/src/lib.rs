//! Bounded DAG synchronization shell, canonical records, domain projections, and explicit effect
//! ports.

#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]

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
