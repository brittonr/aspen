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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortError {
    pub class: &'static str,
    pub message: String,
}

impl PortError {
    pub fn new(class: &'static str, message: impl Into<String>) -> Self {
        Self {
            class,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for PortError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.class)?;
        formatter.write_str(": ")?;
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for PortError {}
