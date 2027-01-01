#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]
//! Imperative shell for Aspen-backed VCS storage: persistent BLAKE3 CAS + Redb index,
//! bidirectional Git / Radicle COB mirror, Jujutsu shared op-log sync, copy-on-write agent
//! workspaces, and standalone `aspen-vcs` CLI.

mod checkout;
pub mod cli;
mod mirror;
mod oplog;
mod vault;

pub mod git_bridge {
    pub use crate::mirror::*;
}
pub mod jj_bridge {
    pub use crate::oplog::*;
}
pub mod store {
    pub use crate::vault::*;
}
pub mod workspace {
    pub use crate::checkout::*;
}

pub use checkout::*;
pub use mirror::*;
pub use oplog::*;
pub use vault::*;
