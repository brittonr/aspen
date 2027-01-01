//! Application-owned capability contracts for membership orchestration.

// r[impl molten.modularity.fabric_boundary.ports]

mod ownership;
mod recovery;

pub use self::ownership::*;
pub use self::recovery::*;
use super::*;
