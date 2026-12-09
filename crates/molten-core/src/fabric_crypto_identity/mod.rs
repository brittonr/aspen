//! Pure cryptographic identity admission and currentness laws.
//!
//! This module never receives private key bytes, backend clients, random
//! generators, files, clocks, Iroh objects, or cryptographic library types.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
#[path = "artifact/auth.rs"]
mod crosscheck;
mod model;
mod platform;
mod records;
mod succession;
mod verdict;

pub use admission::*;
pub use crosscheck::*;
pub use model::*;
pub use platform::*;
pub use records::*;
pub use succession::*;
pub use verdict::*;

#[cfg(test)]
mod tests;
