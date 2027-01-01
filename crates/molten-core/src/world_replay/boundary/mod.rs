//! The replay observation boundary.
//!
//! Molten replays at its semantic host boundary: the Wasm hostcalls, typed
//! effect ports, scheduler decisions, asynchronous deliveries, clocks, entropy
//! streams, external reads, and runtime observations a transition consumes.
//! Native syscalls inside an admitted runtime are outside logical replay.
//!
//! Each replay profile carries a closed source inventory. Every source has one
//! handling class. A recorded-observation source supplies sealed recorded
//! results during replay, and an external mutation is never repeated.
//! Completeness, ordering, request binding, and profile, cohort, and protection
//! identity are decided here, purely, before any transition executes. The
//! shell supplies bytes and runtime observations and cannot waive a blocker.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod claims;
mod completeness;
mod constants;
mod inventory;
mod members;
mod observation;
mod ordering;

pub use claims::*;
pub use completeness::*;
pub use constants::*;
pub use inventory::*;
pub use members::*;
pub use observation::*;
pub use ordering::*;

#[cfg(test)]
mod tests;
