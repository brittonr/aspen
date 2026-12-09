//! Evidence-only peer decisions: bundle handoff, role promotion and demotion, and read-only
//! subscription projection.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod baton;
mod feed;
mod rank;

pub use baton::*;
pub use feed::*;
pub use rank::*;
