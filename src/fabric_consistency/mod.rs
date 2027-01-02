mod binding;
mod canonical;
pub mod chaoscontrol;
pub mod fastpath;
mod lifecycle;
#[path = "live/service.rs"]
mod live_service;
mod operation;
mod operator;
mod outcome;
mod planner;
pub mod raft;

mod binding_facade {
    /// The read consistency a caller requests; owned by the `molten-raft-core` kernel.
    pub use molten_raft_core::model::ReadMode;

    pub use super::binding::Group;
    pub use super::binding::GroupInput;
    pub use super::binding::canonical_group;
    pub use super::lifecycle::apply_outcome;
    pub use super::live_service::plan_replica_start_for_host;
    pub use super::operator::*;
}

mod operation_facade {
    pub use super::operation::ConfigurationTransition;
    pub use super::operation::GroupOpenMode;
    pub use super::operation::PlanDecision;
    pub use super::operation::PortCommandInput;
    pub use super::operation::PortPlan;
    pub use super::operation::plan;
    pub use super::outcome::Input;
    pub use super::outcome::Kind;
    pub use super::outcome::Port;
    pub use super::outcome::normalize;
}

mod schema_consts {
    pub const CONSISTENCY_GROUP_BINDING_SCHEMA: &str = "molten.fabric-consistency.group-binding.v1";
    pub const CONSISTENCY_PORT_PLAN_SCHEMA: &str = "molten.fabric-consistency.operation-plan.v1";
    pub const CONSISTENCY_PORT_OUTCOME_SCHEMA: &str = "molten.fabric-consistency.operation-outcome.v1";
    pub const INITIAL_CONSISTENCY_EPOCH: u64 = 1;
    pub const NEXT_CONSISTENCY_EPOCH_STEP: u64 = 1;
}

mod limit_consts {
    pub const MAX_CONSISTENCY_POLICY_REFS: usize = 32;
    pub const MAX_CONSISTENCY_AUTHORITY_REFS: usize = 16;
    pub const MAX_CONSISTENCY_EVIDENCE_REFS: usize = 32;
    pub const MAX_CONSISTENCY_NON_CLAIMS: usize = 16;
    pub const MAX_CONSISTENCY_DIAGNOSTICS: usize = 16;
    pub const MAX_CONSISTENCY_IDENTIFIER_BYTES: usize = 256;
    pub const MAX_CONSISTENCY_NON_CLAIM_BYTES: usize = 512;
    pub const MAX_CONSISTENCY_COMMAND_BYTES: u64 = 16 * 1024 * 1024;
    pub const MAX_CONSISTENCY_IN_FLIGHT_OPERATIONS: u32 = 4_096;
}

pub use operation::Request;

pub use self::binding_facade::*;
pub use self::limit_consts::*;
pub use self::operation_facade::*;
pub use self::schema_consts::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GroupLifecycle {
    Declared,
    Active,
    Draining,
    Removed,
}

impl GroupLifecycle {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Declared => "declared",
            Self::Active => "active",
            Self::Draining => "draining",
            Self::Removed => "removed",
        }
    }
}

#[cfg(test)]
mod tests;
