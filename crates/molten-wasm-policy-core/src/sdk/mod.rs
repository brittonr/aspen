//! `#![no_std]` Guest Actor SDK and capability-gated typed WIT effect runtime
//! for `molten.wasm.component.effects.v1`.
//!
//! Reduces a fabric actor from hundreds of lines of raw allocator/Preserves glue to a
//! small typed [`FabricActor`] implementation (<50 LOC) backed by canonical packed
//! Preserves effect envelopes, bounded fuel/memory/effect guards, explicit fail-closed
//! per-actor capability allowlists, and deterministic [`EffectAuditReceipt`] emission.

mod call;
mod contract;
mod faults;
mod policy;
mod reply;
mod router;

pub use self::call::*;
pub use self::contract::*;
pub use self::faults::*;
pub use self::policy::*;
pub use self::reply::*;
pub use self::router::*;

/// Losslessly widen `usize` to `u64`, statically enforced at compile time (`usize::BITS <= 64`).
pub(super) const fn usize_to_u64(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}
