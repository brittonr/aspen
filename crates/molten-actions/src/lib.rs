//! Effect manifests, handler profiles, effect handles, and `IOValue` admission shell for Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

mod admission;
mod codec;
mod types;

pub use self::admission::*;
pub use self::codec::*;
pub use self::types::*;

#[cfg(test)]
mod tests;
