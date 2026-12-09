//! The worker runtime: starts the demanded services of a suite over the dataspace kernel's
//! `RuntimeState`, once their dependencies are ready and their startup evidence is present, and
//! records every lifecycle receipt, status, readiness assertion, replay identity and turn context
//! in a replayable report.
//!
//! The shell's `summary` stays in `molten`: [`runtime_summary`] covers reports and suites, and the
//! shell falls back to its rendered service-record summary for every other value.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod codec;
mod engine;
mod fixture;
mod model;

pub use codec::parse_report;
pub use codec::parse_suite;
pub use codec::replay_report;
pub use codec::run_suite_value;
pub use codec::runtime_summary;
pub use codec::suite_value;
pub use engine::run_suite;
pub use fixture::two_service_suite_value;
pub use model::*;

#[cfg(test)]
mod tests;
