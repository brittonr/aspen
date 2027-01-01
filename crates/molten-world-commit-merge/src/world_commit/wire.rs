mod entry;
mod intake;

pub use entry::*;
pub use intake::*;

pub(crate) fn non_claims_value() -> preserves::IOValue {
    molten_preserves_shell::record("non-claims", vec![molten_preserves_shell::sequence(
        WORLD_COMMIT_NON_CLAIMS
            .iter()
            .map(|non_claim| molten_preserves_shell::string(non_claim.as_str()))
            .collect(),
    )])
}
