#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const MAX_WITNESSES: usize = 16;
pub const MAX_WITNESS_LABEL_BYTES: usize = 128;
pub const MAX_WITNESS_CONTRACT_BYTES: usize = 512;

/// Versioned assurance is independent of authentication and branch authority.
// r[impl molten.world_witness.profiles]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum AssuranceProfile {
    LocalGenerationV1,
    IndependentWitnessV1,
}

impl AssuranceProfile {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LocalGenerationV1 => "local-generation-v1",
            Self::IndependentWitnessV1 => "independent-witness-v1",
        }
    }
}

/// Exact reviewed consumer contract; this does not select global trust roots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderContract {
    pub provider_id: String,
    pub contract_id: String,
    pub source_revision: String,
    pub license: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WitnessPolicy {
    pub required_profile: AssuranceProfile,
    pub provider: ProviderContract,
    pub allowed_witnesses: alloc::collections::BTreeSet<String>,
    pub minimum_quorum: usize,
    pub maximum_age: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WitnessSubject {
    pub branch_id: crate::world_head::TipBranchId,
    pub claim_ref: crate::world_head::WorldHeadClaimRef,
    pub generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedCheckpoint {
    pub provider_id: String,
    pub checkpoint_id: String,
    pub revision: u64,
    pub signature_verified: bool,
    pub observed_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighestWitnessState {
    pub subject: WitnessSubject,
    pub checkpoint: SignedCheckpoint,
    pub consistency_predecessor: Option<String>,
    pub quorum: alloc::collections::BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetainedWitnessState {
    /// Explicit initial enrollment, not permission to recover missing state.
    Empty,
    Present(HighestWitnessState),
    Missing,
}
