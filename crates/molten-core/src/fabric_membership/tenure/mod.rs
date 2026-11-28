//! Role-assignment lifecycle, fencing, drain, and succession contracts.

use super::*;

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
