//! Canonical service record and worker runtime `IOValue` facades, checked-in evidence-matrix
//! readback, and testing-hardening receipt builders.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

#[path = "auto_containment/mod.rs"]
mod response;

pub mod auto_containment {
    pub use crate::response::*;
}
#[path = "matrix.rs"]
pub mod evidence_matrix;
pub mod hardening_core;
pub mod registry;
pub mod worker_core;
