#![feature(register_tool)]
#![register_tool(octet)]
#![no_std]
#![forbid(unsafe_code)]
//! Pure `#![no_std]` functional core for Aspen's content-addressed VCS storage, proof-carrying
//! Multi-Raft reference authority, Jujutsu operation DAG, Radicle COB store, and copy-on-write
//! virtual agent workspace registry.

extern crate alloc;

mod engine;
mod objects;

pub mod model {
    pub use crate::objects::*;
}
pub mod state_machine {
    pub use crate::engine::*;
}

#[cfg(test)]
mod tests;

pub use engine::*;
pub use objects::*;
