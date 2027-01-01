//! Canonical Preserves fabric boundary projection, typed port error vocabulary, and Iroh ALPN
//! protocol transport routing shell.

#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]
#![register_tool(tigerstyle)]

#[path = "revocation.rs"]
mod evict;
pub mod fabric;
pub mod hybrid_pq_mesh {
    pub use crate::tunnel::*;
}
mod pqwire;
pub mod revocation {
    pub use crate::evict::*;
}
pub mod transport;
#[path = "hybrid_pq_mesh/mod.rs"]
mod tunnel;
#[path = "unix_peercred/mod.rs"]
mod uds;
pub mod unix_peercred {
    pub use crate::uds::*;
}
