//! World replay shell, canonical records, adapters, and explicit effect ports.

#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]
#![register_tool(tigerstyle)]
#![allow(
    tigerstyle::non_trait_imports,
    reason = "the replay shell composes explicit application-owned ports"
)]
#![allow(
    tigerstyle::path_segment_repetition,
    reason = "world replay protocol names remain explicit at the product boundary"
)]

mod adapters;
mod boundary;
#[path = "precanary/mod.rs"]
pub mod cluster_pre_canary;
pub mod forensic_capsule;
#[path = "rebase/mod.rs"]
pub mod policy_rebase;
mod ports;
pub mod quarantine;
mod records;
mod service;

pub use adapters::*;
pub use boundary::*;
pub use cluster_pre_canary::*;
pub use forensic_capsule::*;
pub use policy_rebase::*;
pub use ports::*;
pub use quarantine::*;
pub use records::*;
pub use service::*;

#[cfg(test)]
mod tests;
