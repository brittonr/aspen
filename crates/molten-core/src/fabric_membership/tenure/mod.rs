//! Role-assignment lifecycle, fencing, drain, and succession contracts.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod guards;
mod handover;
mod heirs;
mod lifecycle;
mod vocab;

pub use guards::*;
pub use handover::*;
pub use heirs::*;
pub use lifecycle::*;
pub use vocab::*;
