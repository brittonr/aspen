//! Authority identity, contexts, grant currentness, admission, gatekeeper live refs, and
//! revocation cleanup.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod admission;
mod inputs;
pub mod nominal;
mod records;
mod rules;
mod types;

pub use admission::*;
pub use inputs::*;
pub use nominal::CurrentnessRequestRefs;
pub use nominal::admit_context_refs;
pub use nominal::admit_currentness_request;
pub use records::*;
pub use rules::*;
pub use types::*;

/// The grant epoch of a context that names no `not_before` bound.
pub const AUTHORITY_DEFAULT_GRANT_EPOCH: u64 = 0;
/// Receipt diagnostic stating that capability-scope admission makes no principal or key claim.
pub const CAPABILITY_SCOPE_NON_CLAIM: &str = "principal-and-key-currentness-not-claimed";
