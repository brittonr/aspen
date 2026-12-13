//! Canonical Preserves fabric boundary projection, typed port error vocabulary, and Iroh ALPN
//! protocol transport routing shell.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

pub mod fabric;
pub mod transport;
