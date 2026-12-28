//! Non-interconvertible verified trust anchors (`DevTrustAnchor` vs `ProductionTrustAnchor`) with
//! private constructors and authenticated wire domain separation.
//!
//! Pure `#![no_std]` + `alloc`: moves dev/production confusion from a runtime check to both a
//! compile-time type error and a cryptographic wire-domain separation failure.
// r[impl molten.authority.trust_domain_isolation]

mod codec;
mod gate;
mod local;
mod verdict;
mod verified;

pub use gate::*;
pub use local::*;
pub use verdict::*;
pub use verified::*;

/// Cryptographic wire domain separator for local dev-ephemeral clusters.
pub const DEV_TRUST_WIRE_DOMAIN: &str = "aspen.trust.dev-ephemeral.v1";
/// Cryptographic wire domain separator for verified production clusters.
pub const PRODUCTION_TRUST_WIRE_DOMAIN: &str = "aspen.trust.production.v1";
/// Authenticated wire prefix for dev-ephemeral tokens.
pub const DEV_TRUST_WIRE_PREFIX: &str = "aspen.trust.dev-ephemeral.v1:";
/// Authenticated wire prefix for production tokens.
pub const PRODUCTION_TRUST_WIRE_PREFIX: &str = "aspen.trust.production.v1:";
/// Startup receipt schema recorded by dev-ephemeral clusters.
pub const DEV_EPHEMERAL_RECEIPT_SCHEMA: &str = "dev-ephemeral-startup-receipt-v1";
/// Receipt trust marker emitted by dev-ephemeral admission.
pub const DEV_RECEIPT_TRUST_LABEL: &str = "trust=dev-ephemeral";
/// Receipt trust marker emitted by production admission.
pub const PRODUCTION_RECEIPT_TRUST_LABEL: &str = "trust=production";
