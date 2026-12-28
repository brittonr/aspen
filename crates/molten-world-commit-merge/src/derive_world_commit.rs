//! Witnessed functional world commits binding `mantle-vcs` code/policy derivations to
//! `FreshAdmission` world promotion.
//!
//! Pure functional core: binds a validated [`crate::world_commit::CanonicalWorldCommit`] to a
//! content-addressed `mantle.vcs.commit-derivation.v1` code/policy derivation and an independently
//! rechecked `FreshAdmission` witness (Basalt/UCAN live branch authority), emitting a canonical
//! Preserves promotion record with deterministic BLAKE3 `promotion_digest`.

mod model;
mod promotion;

#[cfg(test)]
mod tests;

pub use model::FreshAdmissionPort;
pub use model::FreshAdmissionWitness;
pub use model::MantleCodePolicyDerivation;
pub use model::WitnessedFunctionalWorldCommit;
pub use model::WitnessedWorldPromotionInput;
pub use promotion::build_witnessed_functional_world_commit;
pub use promotion::promote_with_fresh_admission;
pub use promotion::verify_witnessed_functional_world_commit;

/// Schema identifier for witnessed Derive-the-World functional commits.
pub const DERIVE_WORLD_COMMIT_SCHEMA_V1: &str = "molten.derive-world-commit.v1";

/// Canonical Preserves record label for witnessed Derive-the-World functional commits.
pub const DERIVE_WORLD_COMMIT_RECORD: &str = "molten-derive-world-commit-v1";

/// Expected Mantle VCS derivation schema bound to world commits.
pub const MANTLE_DERIVATION_SCHEMA_V1: &str = "mantle.vcs.commit-derivation.v1";

/// Required hardware-rooted UKI + GF(256) threshold status line before promotion.
pub const REQUIRED_UKI_THRESHOLD_STATUS_LINE: &str = "UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED";
