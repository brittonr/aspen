//! World commit canonical codec/capture-restore shell and typed world diff/merge shell facades.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

mod lineage;

pub mod derive_world_commit {
    pub use crate::lineage::*;
}
pub mod world_commit;
pub mod world_merge;
