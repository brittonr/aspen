//! Octet source-gate policy, receipt validation, warning baseline,
//! review manifest, and closure verification for Aspen.

#![forbid(unsafe_code)]

#[path = "gate/mod.rs"]
mod verdict;

pub use self::verdict::*;
