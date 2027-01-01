#![feature(register_tool)]
#![register_tool(octet)]
#![no_std]
#![forbid(unsafe_code)]
//! Pure functional core for Aspen's native envelope-encrypted Vault Authority.
//!
//! Zero filesystem I/O, zero networking, zero ambient clocks, zero ambient randomness, and zero
//! plaintext retention inside replicated catalog state (`SecretCatalog`), `Debug` formatting, or
//! serialized audit, metadata, and receipt representations.

extern crate alloc;

mod attest;
mod boot;
mod crypto;
mod emergency;
mod escrow;
pub(crate) mod frost_custody {
    pub use crate::escrow::*;
}
mod fsguard;
mod hardware;
mod identity;
mod journal;
mod ledger;
mod policy;
mod replicated;
mod shamir;
pub(crate) mod threshold {
    pub use crate::shamir::*;
}
mod tokens;
pub(crate) mod uki_attest {
    pub use crate::boot::*;
}

#[cfg(test)]
mod tests;

mod core_api {
    pub use crate::attest::*;
    pub use crate::crypto::*;
    pub use crate::identity::*;
    pub use crate::journal::*;
    pub use crate::ledger::*;
    pub use crate::policy::*;
    pub use crate::replicated::*;
    pub use crate::tokens::*;
}

mod custody_api {
    pub use crate::boot::*;
    pub use crate::emergency::*;
    pub use crate::escrow::*;
    pub use crate::fsguard::*;
    pub use crate::hardware::*;
    pub use crate::shamir::*;
}

pub use core_api::*;
pub use custody_api::*;

/// Alias naming [`SecretAcl`] as a policy record for Aspen vault callers.
pub type SecretPolicy = policy::SecretAcl;
