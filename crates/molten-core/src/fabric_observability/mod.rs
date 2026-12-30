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
#[path = "ebpf/mod.rs"]
mod kprobe;
mod limits;
mod model;
mod recorder;
mod relay;
mod scrubbing;
mod stepper;
mod validation;
mod vitals;

pub use aggregation::*;
pub use audit::*;
pub use kprobe::*;
pub use limits::*;
pub use model::*;
pub use recorder::*;
pub use relay::*;
pub use scrubbing::*;
pub use stepper::*;
pub use validation::*;
pub use vitals::*;

#[cfg(test)]
mod tests;
