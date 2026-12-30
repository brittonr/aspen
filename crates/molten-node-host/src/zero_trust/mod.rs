//! Zero-Trust & Continuity host-side adapters (`molten-node-host`):
//! - Linux `AF_UNIX` `SO_PEERCRED` / `SO_PEERPIDFD` local listener & provenance extraction
//!   (`unix_peercred`)
//! - Continuity GC-root hold manifest coordination & authority-gated release
//!   (`continuity_gc_holds`)
//! - Offline zero-network, zero-Raft Break-Glass Local Recovery host adapter (`break_glass_host`)
//! - Two-phase `Audit -> Enforce` Zero-Trust host rollout controller (`rollout_controller`)
//! - Read-only Linux eBPF observation -> quarantine -> redacted forensic capture bridge
//!   (`ebpf_containment_host`)

#[path = "unix_peercred/mod.rs"]
pub(crate) mod ipc;
#[path = "rollout_controller/mod.rs"]
pub(crate) mod phases;
#[path = "continuity_gc_holds/mod.rs"]
pub(crate) mod pins;
#[path = "break_glass_host/mod.rs"]
pub(crate) mod rescue;
#[path = "ebpf_containment_host/mod.rs"]
pub(crate) mod sandbox;

#[cfg(test)]
mod tests;

pub use ipc::*;
pub use phases::*;
pub use pins::*;
pub use rescue::*;
pub use sandbox::*;
