//! Signed evidence receipts, verification keys, key revocations and keyring policy.
//!
//! A signed receipt wraps a canonical receipt with its subject ref, signer, purpose and trust root.
//! The signature is the local fixture algorithm [`SIGNATURE_ALGORITHM`]: BLAKE3 over the receipt's
//! canonical packed bytes followed by the NUL-separated signer, purpose, trust root and key. A
//! signed receipt is evidence only; it grants no authority.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod check;
mod custody;
mod encode;
mod fields;
mod model;

pub use check::*;
pub use custody::*;
pub use encode::*;
pub use model::*;

pub const SIGNATURE_ALGORITHM: &str = "blake3-local-fixture-v1";
pub const PASS_EVIDENCE_PURPOSE: &str = "pass-evidence";
pub const SIGNED_RECEIPT_KEY_STATUS_CURRENT: &str = "current";

const MAX_SIGNED_RECEIPT_PARENTS: usize = 256;
const MAX_SIGNED_KEY_RECORDS: usize = 4096;
const _: () = assert!(MAX_SIGNED_RECEIPT_PARENTS > 0);
const _: () = assert!(MAX_SIGNED_KEY_RECORDS > 0);

#[cfg(test)]
mod tests;
