//! Zero-Trust & Continuity host-side adapters (`molten-node-host`):
//! - Linux `AF_UNIX` `SO_PEERCRED` / `SO_PEERPIDFD` local listener & provenance extraction
//!   (`unix_peercred`)
//! - Continuity GC-root hold manifest coordination & authority-gated release
//!   (`continuity_gc_holds`)
//! - Offline zero-network, zero-Raft Break-Glass Local Recovery host adapter (`break_glass_host`)
//! - Two-phase `Audit -> Enforce` Zero-Trust host rollout controller (`rollout_controller`)
//! - Read-only Linux eBPF observation -> quarantine -> redacted forensic capture bridge
//!   (`ebpf_containment_host`)

pub mod break_glass_host;
pub mod continuity_gc_holds;
pub mod ebpf_containment_host;
pub mod rollout_controller;
pub mod unix_peercred;

#[cfg(test)]
mod tests;

pub use break_glass_host::*;
pub use continuity_gc_holds::*;
pub use ebpf_containment_host::*;
pub use rollout_controller::*;
pub use unix_peercred::*;
