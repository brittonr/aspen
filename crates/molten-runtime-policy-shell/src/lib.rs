//! Octet remediation planning, control-registry quorum persistence, service supervision facade,
//! provenance lineage admission, and node profile config resolution.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

pub(crate) mod bounded {
    pub(crate) use molten_preserves_core::bounded::VecSink;
}

pub mod lineage_meta;
pub mod node_profile_config_core;
pub mod quorum;
pub mod remediator;
mod verify;
pub mod source_gate_trust {
    pub use crate::verify::*;
}
pub mod watchdog;
