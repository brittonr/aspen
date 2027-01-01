// r[impl molten.system_extension.native_host.neutrality]
//! Pure native system-extension host admission and recovery decisions.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
mod model;
mod recovery;

#[cfg(test)]
mod tests;

pub use admission::*;
pub use model::*;
pub use recovery::*;
