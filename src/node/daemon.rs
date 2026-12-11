//! Node daemon: local lifecycle, control dispatch, the control service, live Iroh ingress, and live
//! workflow bundles over a capability-scoped state root.

#[path = "daemon/mod.rs"]
mod tree;

pub use self::tree::*;
