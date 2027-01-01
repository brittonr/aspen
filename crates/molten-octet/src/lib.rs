//! Octet source-gate policy, receipt validation, warning baseline,
//! review manifest, and closure verification for Aspen.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

#[path = "gate/mod.rs"]
mod verdict;

pub use self::verdict::*;
