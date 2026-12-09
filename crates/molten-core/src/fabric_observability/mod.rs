//! Pure, bounded fabric observability and read-only integrity laws.
//!
//! This module receives in-memory facts only. It does not read clocks, files,
//! stores, exporters, processes, networks, environment state, or adapter
//! handles, and it never performs repair or other mutation.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod aggregation;
mod audit;
mod model;
#[path = "ebpf/mod.rs"]
mod probe;
mod relay;
mod validation;
mod vitals;

pub use aggregation::*;
pub use audit::*;
pub use model::*;
pub use probe::*;
pub use relay::*;
pub use validation::*;
pub use vitals::*;

#[cfg(test)]
mod tests;
