//! `#![no_std]` `noble-admit-core` trust-root admission kernel and non-deserializable
//! [`PinnedTrustRoot`] boundary for `source-gate-trust`.
//!
//! Security invariants:
//! - [`PinnedTrustRoot`] intentionally does NOT implement `serde::Deserialize` or any untrusted
//!   Preserves/JSON decoder; it can only be constructed from a compiled TCB anchor
//!   ([`PinnedTrustRoot::from_compiled_anchor`]) or a store-root attestation cryptographically
//!   verified against a compiled anchor ([`PinnedTrustRoot::from_attested_store`]).
//! - Every `source-gate-trust` admission call verifies a canonical
//!   `kamacite-preserves-packed-canonical-v2` `vein_envelope` strictly against an externally
//!   supplied `&PinnedTrustRoot` (or `&PinnedTrustRootSet`), never against a public key extracted
//!   from the untrusted payload.
//! - Legacy JSON inspection ([`inspect_legacy_json_audit_only`]) is strictly diagnostic-only and
//!   can never produce an [`AdmittedSourceGateTrust`] witness.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

#[path = "verify.rs"]
mod check;
#[path = "error.rs"]
mod fault;
mod keyring;
#[path = "envelope.rs"]
mod wire;

#[cfg(test)]
mod tests;

pub use self::check::*;
pub use self::fault::*;
pub use self::keyring::*;
pub use self::wire::*;
