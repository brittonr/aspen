//! Protocol-aware simulation oracles.
//!
//! An extension emits bounded canonical projections of its admitted state at
//! each transition. This core admits them under a typed profile, assembles
//! them into a cohort by participant and logical position, and evaluates
//! safety and liveness independently of the transition under test: a reported
//! invariant name or pass list never establishes success. Results keep their
//! level and their earliest failure; missing or conflicting observations stay
//! incomplete instead of passing. Novelty identities and work counters are
//! canonical and deterministic, and evidence binds every identity with explicit
//! non-claims. The extension owns its projection meaning through
//! [`ProtocolSemantics`]; the core is workload-neutral and performs no I/O.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod assembly;
mod bundle;
mod capture;
mod checks;
mod encoding;
mod exploration;
mod settings;

pub use assembly::*;
pub use bundle::*;
pub use capture::*;
pub use checks::*;
pub use encoding::*;
pub use exploration::*;
pub use settings::*;

#[cfg(test)]
mod tests;
