//! Ergonomic Guest Actor SDK and capability-gated typed WIT effect dispatcher
//! for `molten-spacewasm` (`molten.wasm.component.effects.v1`).
//!
//! Bridges the `<50 LOC` [`FabricActor`] programming model and [`TypedEffectDispatcher`]
//! directly into SpaceWasm's canonical Preserves hostcall rail and
//! [`crate::authority::EffectPort`].

mod bridge;
mod codec;
mod envelope;
mod router;
#[cfg(test)]
mod tests;
mod types;

pub use bridge::*;
pub use envelope::*;
pub use router::*;
pub use types::*;
