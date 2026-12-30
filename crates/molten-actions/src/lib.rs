//! Effect manifests, handler profiles, effect handles, and `IOValue` admission shell for Aspen.

#![forbid(unsafe_code)]

mod admission;
mod codec;
mod types;

pub use self::admission::*;
pub use self::codec::*;
pub use self::types::*;

#[cfg(test)]
mod tests;
