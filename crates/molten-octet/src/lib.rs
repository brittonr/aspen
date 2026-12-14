//! Octet source-gate policy, receipt validation, warning baseline,
//! review manifest, and closure verification for Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

mod gate;

pub use self::gate::*;
