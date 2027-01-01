//! World execution snapshot orchestration, ChaosControl descriptor translation,
//! VM Cohort clone planning, and local Redb runtime-spine materialization for Aspen.

#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]

mod chaoscontrol;
mod continuity;
mod local;
#[path = "local/admission.rs"]
mod localadmission;
#[path = "local/profile.rs"]
mod localprofile;
#[path = "local/runtime.rs"]
mod localruntime;
mod ports;
mod records;
mod service;
#[cfg(feature = "world-snapshot-vm-cohort")]
mod vm;

pub use chaoscontrol::*;
pub use continuity::*;
pub use local::*;
pub use localadmission::*;
pub use localprofile::*;
pub use localruntime::*;
pub use ports::*;
pub use records::*;
pub use service::*;
#[cfg(feature = "world-snapshot-vm-cohort")]
pub use vm::*;

#[cfg(test)]
mod tests;
