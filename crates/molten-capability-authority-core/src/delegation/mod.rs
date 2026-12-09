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

pub use admission::admit_authority;
pub use admission::admit_capability_scope;
pub use admission::authority_grant_currentness;
pub use admission::cleanup_for_revocation;
pub use admission::gatekeeper_resolve_live_ref;
pub use admission::replay_verify_receipt;
pub use admission::revocation_hits_context;
pub use inputs::AuthorityAdmissionInput;
pub use inputs::AuthorityGrantCurrentnessInput;
pub use inputs::ContextValueInput;
pub use inputs::IdentityValueInput;
pub use inputs::ReceiptValueInput;
pub use inputs::RevocationValueInput;
pub use nominal::admit_context_refs;
pub use nominal::admit_currentness_request;
pub use records::bound_authority_ref;
pub use records::capability_ref;
pub use records::capability_value;
pub use records::context_value;
pub use records::identity_value;
pub use records::parse_context;
pub use records::parse_identity;
pub use records::parse_revocation;
pub use records::parse_revocations;
pub use records::receipt_value;
pub use records::revocation_value;
pub use rules::attenuation_allows;
pub use rules::capability_allows_current_action;
pub use rules::capability_name_matches;
pub use rules::require_ref;
pub use rules::validate_capability;
pub use rules::validate_identity_type;
pub use rules::validate_non_empty;
pub use rules::validate_refs;
pub use rules::validate_revocation_target;
pub use types::Admission;
pub use types::AuthorityGrantCurrentness;
pub use types::Capability;
pub use types::Context;
pub use types::Identity;
pub use types::LiveRef;
pub use types::Receipt;
pub use types::Revocation;

/// The grant epoch of a context that names no `not_before` bound.
pub const AUTHORITY_DEFAULT_GRANT_EPOCH: u64 = 0;
/// Receipt diagnostic stating that capability-scope admission makes no principal or key claim.
pub const CAPABILITY_SCOPE_NON_CLAIM: &str = "principal-and-key-currentness-not-claimed";
