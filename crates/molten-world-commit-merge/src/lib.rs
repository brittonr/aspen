//! World commit canonical codec/capture-restore shell and typed world diff/merge shell facades.

#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]
#![register_tool(tigerstyle)]

mod lineage;

pub mod derive_world_commit {
    pub use crate::lineage::*;
}
pub mod world_commit;
pub mod world_merge;
