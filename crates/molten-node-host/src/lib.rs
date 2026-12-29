//! Capability-rooted node host boundary for Molten.
//!
//! This crate owns local node-state and typed local-store authority. It does
//! not own CLI parsing, operator presentation, release policy, workload
//! semantics, or test harness orchestration.

#![forbid(unsafe_code)]
#![cfg_attr(unix, feature(peer_credentials_unix_socket))]

pub mod compute_agent;
pub mod error;
pub mod local_personal;
pub mod local_store;
#[path = "node/state/mod.rs"]
pub mod node_state;
pub mod observability;
pub mod serve_loop;
pub mod zero_trust;

pub mod continuity_dataspace {
    pub use molten_dataspace_core::continuity::*;
}

pub mod continuity_holds {
    pub use molten_preserves_core::identity::ContentRef;
    pub use molten_retention_core::continuity_holds::*;
}

pub mod core_api {
    pub use molten_core::*;
}

pub mod prelude {
    pub use crate::compute_agent::*;
    pub use crate::error::Failure;
    pub use crate::error::Result;
    pub use crate::local_personal::*;
    pub use crate::local_store::*;
    pub use crate::node_state::*;
    pub use crate::observability::*;
    pub use crate::serve_loop::*;
}
