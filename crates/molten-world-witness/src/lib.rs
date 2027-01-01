//! Independent world-head witness provider boundary, Basalt/UCAN live branch authority,
//! durable staging/recovery, and Redb witness storage for Aspen.

#![forbid(unsafe_code)]

pub mod authority;
mod lifecycle;
pub mod provider;
mod records;
pub mod recovery;
pub(crate) mod store;

#[cfg(test)]
mod tests;

pub use lifecycle::*;
pub use ports::*;
pub use records::*;
pub use recovery::resume::*;
pub use store::*;

mod ports {
    /// The fresh callback authenticates the actual claim and observes Basalt/UCAN
    /// branch authority. A provider response is never supplied as branch authority.
    pub trait FreshAdmission {
        fn witness_policy_ref(&mut self) -> molten_node_host::error::Result<String>;
        fn recheck(
            &mut self,
            claim: &molten_world_head::CanonicalTipClaim,
            observed: Option<&molten_core::world_head::TipState>,
        ) -> molten_node_host::error::Result<molten_world_head::TipFreshAdmission>;
    }

    pub trait WitnessRecheck {
        fn recheck(
            &mut self,
            claim: &molten_world_head::CanonicalTipClaim,
            observed: Option<&molten_core::world_head::TipState>,
            retained: molten_core::world_witness::RetainedWitnessState,
        ) -> molten_node_host::error::Result<(
            molten_world_head::TipFreshAdmission,
            molten_core::world_witness::CurrentnessInput,
        )>;
    }

    /// Shell-selected wall clock. Witness cores observe Unix time only through this port.
    pub trait WallClock {
        fn unix_seconds(&mut self) -> molten_node_host::error::Result<u64>;
    }

    pub struct Transition<'a> {
        pub claim: &'a molten_world_head::CanonicalTipClaim,
        pub plan: &'a molten_core::world_head::TipTransitionPlan,
        pub authentication_ref: &'a str,
        pub authority_ref: &'a str,
        pub currentness: molten_core::world_witness::CurrentnessInput,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Outcome {
        Committed {
            receipt_ref: String,
        },
        AlreadyComplete,
        Superseded,
        Uncertain {
            operation_ref: String,
            phase: UncertaintyPhase,
        },
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum UncertaintyPhase {
        Staging,
        Reserve,
        LocalCommit,
        ExternalCommit,
        Orphan,
    }
}
