//! Authority identity, contexts, grant currentness, admission, gatekeeper live refs, and
//! revocation cleanup.

mod inputs;
pub mod nominal;
mod rules;
mod types;

pub use inputs::AuthorityAdmissionInput;
pub use inputs::AuthorityGrantCurrentnessInput;
pub use inputs::ContextValueInput;
pub use inputs::IdentityValueInput;
pub use inputs::ReceiptValueInput;
pub use inputs::RevocationValueInput;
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
