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

pub use self::call::EffectRequest;
pub use self::contract::ActorTurnOutcome;
pub use self::contract::FabricActor;
pub use self::contract::GuestContext;
pub use self::contract::run_actor_turn;
pub use self::faults::EffectAuditOutcome;
pub use self::faults::EffectAuditReceipt;
pub use self::faults::EffectCodecError;
pub use self::faults::EffectDispatchError;
pub use self::faults::GuestGuardError;
pub use self::policy::ActorCapabilityAllowlist;
pub use self::policy::BoundedGuestGuard;
pub use self::policy::EffectBudget;
pub use self::policy::EffectCapability;
pub use self::reply::EffectResponse;
pub use self::router::EffectBackend;
pub use self::router::GuestEffectHost;
pub use self::router::TypedEffectDispatcher;

/// Canonical profile identifier for the typed WIT effect runtime.
pub const EFFECT_RUNTIME_PROFILE_ID: &str = crate::component::profile::HOST_PROFILE_ID;
/// Canonical schema identifier for typed WIT effect requests.
pub const EFFECT_REQUEST_SCHEMA: &str = "molten.component-effect-request.v1";
/// Canonical schema identifier for typed WIT effect responses.
pub const EFFECT_RESPONSE_SCHEMA: &str = "molten.component-effect-response.v1";
/// Canonical schema identifier for deterministic effect audit receipts.
pub const EFFECT_AUDIT_RECEIPT_SCHEMA: &str = "molten.component-effect-audit-receipt.v1";

/// Default maximum encoded request/response envelope size in bytes (64 KiB).
pub const DEFAULT_MAX_EFFECT_PAYLOAD_BYTES: u64 = 65_536;
/// Default fuel ceiling per actor turn.
pub const DEFAULT_TURN_FUEL_BUDGET: u64 = 100_000;
/// Default fuel cost charged per effect invocation.
pub const DEFAULT_FUEL_PER_EFFECT: u64 = 250;
/// Default maximum effect calls permitted in one actor turn.
pub const DEFAULT_MAX_EFFECTS_PER_TURN: u32 = 64;
/// Default guest scratch memory budget in bytes (256 KiB).
pub const DEFAULT_GUEST_MEMORY_LIMIT_BYTES: u64 = 262_144;

/// Losslessly widen `usize` to `u64`, statically enforced at compile time (`usize::BITS <= 64`).
pub(super) const fn usize_to_u64(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}
