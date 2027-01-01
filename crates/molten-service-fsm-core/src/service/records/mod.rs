//! Canonical service records: manifests, demands, statuses, supervisors, links, monitors, restart
//! policies and decisions, lifecycle and cleanup receipts.
//!
//! Each `*_value` builder validates its input and returns the canonical record; each `parse_*`
//! reader accepts exactly the records the shell's `IOValue` parser accepted, reports the record's
//! `blake3:` identity and denies with the shell's message. The sensitive-marker scan of the shell's
//! `unit_summary` reads rendered text, so it stays in the shell; [`service_summary_text`]
//! renders the parsed summary once the shell has decided whether it is redacted.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod checks;
mod codec;
mod inputs;
mod kinds;
mod render;
mod rules;

pub use codec::*;
pub use inputs::*;
pub use kinds::*;
pub use render::SummaryRedaction;
pub use render::unit_summary_text;
pub use rules::MAX_SERVICE_CHECKS;
pub use rules::MAX_SERVICE_DIAGNOSTICS;
pub use rules::MAX_SERVICE_IDS;
pub use rules::MAX_SERVICE_REFS;

#[cfg(test)]
mod tests;
