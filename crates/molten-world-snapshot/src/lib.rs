//! World execution snapshot orchestration, ChaosControl descriptor translation,
//! VM Cohort clone planning, and local Redb runtime-spine materialization for Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "the world-snapshot shell owns canonical records and later narrow effect adapters"
    )
)]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "world-snapshot protocol names stay explicit at the product boundary"
    )
)]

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
