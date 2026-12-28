//! Live pooled-mesh + handle-rooted `/iroh-bytes/4` replication transfer shell.
//!
//! Wires verified durable `/iroh-bytes/4` blob transfer and compact transport ACK
//! uncertainty classification into `content_replication` without preloaded in-memory
//! `BTreeMap` payloads.

// r[impl molten.content_replication.live_pooled_mesh_transfer]

mod adapter;
mod classification;
mod content;
mod reconcile;
mod terminal;

pub use adapter::*;
pub use classification::*;
pub use content::*;
pub use reconcile::*;
#[cfg(test)]
pub use terminal::*;
