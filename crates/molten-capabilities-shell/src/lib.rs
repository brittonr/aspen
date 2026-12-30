//! Capability token admission, UCAN verification receipts, and claim authority `IOValue` shell for
//! Aspen.

#![forbid(unsafe_code)]

#[path = "claim/authority.rs"]
pub mod claim_authority;
pub mod tokens;

pub use claim_authority::*;
pub use tokens::*;
