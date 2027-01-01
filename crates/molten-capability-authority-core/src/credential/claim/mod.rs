//! Claim subject selectors, authority claims, claim admission, downstream use, and peer
//! diagnostics. A claim is evidence only: it never grants authority until an exact subsystem gate
//! consumes a matching admitted claim.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod breadth;
mod constants;
mod decisions;
mod findings;
mod records;
mod types;

pub use breadth::*;
pub use constants::*;
pub use decisions::*;
pub use records::*;
pub use types::*;
