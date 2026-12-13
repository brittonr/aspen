//! Capability token admission, UCAN verification receipts, and claim authority `IOValue` shell for
//! Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

#[path = "claim/authority.rs"]
pub mod claim_authority;
pub mod tokens;

pub use claim_authority::*;
pub use tokens::*;
