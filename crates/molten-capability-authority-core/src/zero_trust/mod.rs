//! Pure `#![no_std]` zero-trust authority kernels for Aspen (Wave 2 `t1`, `t3`, `t6`, `t8`, `t9`,
//! `t10`).
//!
//! - [`attestation`]: shared non-constructible [`VerifiedHardwareAttestationWitness`] and
//!   hardware-backed verification port (`UnwiredHardwareAttestationVerifier` fails closed).
//! - [`local_peer`]: kernel-verified `AF_UNIX` `SO_PEERCRED`/`SO_PEERPIDFD` capability holder
//!   binding laws (`t1`).
//! - [`ephemeral_lease`]: `<= 15m` (`900s`) ephemeral hardware-attested capability leases (`t3`) +
//!   `2-of-4` threshold quorum & offline Break-Glass Local Recovery drill witnesses (`t6`).
//! - [`rollout`]: two-phase `Audit -> Enforce` rollout state machine with mandatory clean-soak +
//!   offline Break-Glass drill prerequisites and emergency rollback (`t8`).
//! - [`npkg_gate`]: `.npkg v3` decision-gate bundle admission parity model with `NLD1` replay port
//!   and explicit `noble-lang` non-claims (`t9`).
//! - [`containment_witness`]: non-constructible [`AutoContainmentPolicyAuthorityWitness`]
//!   cross-checked against compile-time [`PROTECTED_RESCUE_ALLOWLIST`] (`t10`).

#[path = "attestation.rs"]
mod hw;
pub mod attestation {
    pub use super::hw::*;
}
#[path = "containment_witness.rs"]
mod quarantine;
pub mod containment_witness {
    pub use super::quarantine::*;
}
#[path = "ephemeral_lease.rs"]
mod shortterm;
pub mod ephemeral_lease {
    pub use super::shortterm::*;
}
#[path = "local_peer.rs"]
mod socketauth;
pub mod local_peer {
    pub use super::socketauth::*;
}
#[path = "npkg_gate.rs"]
mod pkgrule;
pub mod npkg_gate {
    pub use super::pkgrule::*;
}
#[path = "rollout.rs"]
mod staging;
pub mod rollout {
    pub use super::staging::*;
}

#[cfg(test)]
mod tests;

pub use self::attestation::*;
pub use self::containment_witness::*;
pub use self::ephemeral_lease::*;
pub use self::local_peer::*;
pub use self::npkg_gate::*;
pub use self::rollout::*;
