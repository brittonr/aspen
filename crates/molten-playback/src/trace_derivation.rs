//! Wire-compatible `mantle.vcs.commit-derivation.v1` encoding for Molten
//! vat/dataspace replay logs.
//!
//! Each derivation pins `(initial_state_hash, policy_tree_hash,
//! handler_profile_hash, effect_log_hash)` into canonical `recipe_digest` and
//! `tool_closure_digest` inputs and computes the exact domain-separated BLAKE3
//! `derivation_id` defined by `mantle.vcs.commit-derivation.v1`.

mod codec;
mod digest;
mod error;
mod model;
#[cfg(test)]
mod tests;

pub use self::digest::compute_mantle_commit_derivation_id;
pub use self::digest::compute_tool_closure_digest;
pub use self::digest::compute_trace_recipe_digest;
pub use self::digest::is_canonical_blake3_hex;
pub use self::error::TraceDerivationError;
pub use self::model::MoltenTraceDerivationV1;

/// Wire schema version matching `mantle.vcs.commit-derivation.v1`.
pub const COMMIT_DERIVATION_SCHEMA_V1: &str = "mantle.vcs.commit-derivation.v1";

/// Domain-separation tag matching `mantle.vcs.commit-derivation.v1`.
pub const COMMIT_DERIVATION_DOMAIN_V1: &str = "mantle.vcs.commit-derivation.v1";

/// Execution mode label emitted on the Mantle commit-derivation wire format.
pub const MOLTEN_TRACE_DERIVATION_MODE: &str = "hermetic_recipe";

/// Domain tag for the canonical recipe digest binding initial state, policy tree, and effect log.
pub const MOLTEN_TRACE_RECIPE_DOMAIN_V1: &str = "aspen.molten-trace-recipe.v1";

/// Domain tag for the canonical tool-closure digest binding the handler profile.
pub const MOLTEN_TRACE_TOOL_CLOSURE_DOMAIN_V1: &str = "aspen.molten-trace-tool-closure.v1";

/// Maximum parent tree digests admitted in a single derivation.
pub const MAX_TRACE_PARENT_TREES: usize = 256;
