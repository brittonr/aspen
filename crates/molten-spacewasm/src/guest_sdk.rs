//! Ergonomic Guest Actor SDK and capability-gated typed WIT effect dispatcher
//! for `molten-spacewasm` (`molten.wasm.component.effects.v1`).
//!
//! Bridges the `<50 LOC` [`FabricActor`] programming model and [`TypedEffectDispatcher`]
//! directly into SpaceWasm's canonical Preserves hostcall rail and
//! [`crate::authority::EffectPort`].

mod codec;
mod dispatcher;
mod envelope;
mod port;
#[cfg(test)]
mod tests;
mod types;

pub use dispatcher::TypedEffectDispatcher;
pub use envelope::EffectRequest;
pub use envelope::EffectResponse;
pub use port::FabricActor;
pub use port::GuestContext;
pub use port::SpaceWasmEffectPort;
pub use types::EFFECT_AUDIT_RECEIPT_SCHEMA;
pub use types::EFFECT_HOSTCALL_NAME;
pub use types::EFFECT_PROFILE_ID;
pub use types::EFFECT_REQUEST_SCHEMA;
pub use types::EFFECT_RESPONSE_SCHEMA;
pub use types::EffectAuditOutcome;
pub use types::EffectAuditReceipt;
pub use types::EffectBackend;
pub use types::EffectBudget;
pub use types::EffectCapability;
pub use types::EffectDispatchError;
