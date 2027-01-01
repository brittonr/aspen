//! World replay shell, canonical records, adapters, and explicit effect ports.

#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]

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

mod facade {
    pub use crate::adapters::*;
    pub use crate::boundary::*;
    pub use crate::ports::*;
    pub use crate::records::*;
    pub use crate::service::*;
}

pub use cluster_pre_canary::*;
pub use facade::*;
pub use forensic_capsule::*;
pub use policy_rebase::*;
pub use quarantine::*;

#[cfg(test)]
mod tests;
