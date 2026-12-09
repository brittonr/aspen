//! Consensus evidence around the registry: replica placement reports, non-claim boundary receipts,
//! and deterministic fault-scenario simulations.

// Each module is mounted under a name its items do not repeat.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[path = "claim.rs"]
mod limits;
#[path = "simulation.rs"]
mod rehearsal;
#[path = "placement.rs"]
mod siting;

pub use limits::consensus_claim_boundary_receipt;
pub use limits::parse_consensus_claim_boundary_receipt;
pub use rehearsal::parse_consensus_simulation_receipt;
pub use rehearsal::run_consensus_simulation;
pub use siting::consensus_placement_report;
pub use siting::parse_consensus_placement_report;

type PackedValue = molten_preserves_core::model::PackedValue;

const CONSENSUS_PLACEMENT_REPORT_SCHEMA: &str = "molten.consensus.placement-report.v1";
const CONSENSUS_NON_CLAIM_RECEIPT_SCHEMA: &str = "molten.consensus.non-claim-receipt.v1";
const CONSENSUS_SIMULATION_RECEIPT_SCHEMA: &str = "molten.consensus.simulation-receipt.v1";
const CONSENSUS_PLACEMENT_FIELD_COUNT: u64 = 13;
const CONSENSUS_NON_CLAIM_FIELD_COUNT: u64 = 8;
const CONSENSUS_SIMULATION_FIELD_COUNT: u64 = 13;
const MAJORITY_QUORUM_DIVISOR: usize = 2;
const MAJORITY_QUORUM_OFFSET: usize = 1;
pub const SCENARIO_MAJORITY_PROGRESS: &str = "majority-progress";
pub const SCENARIO_MINORITY_DENIAL: &str = "minority-denial";
pub const SCENARIO_STALE_READ_CLASSIFICATION: &str = "stale-read-classification";
pub const SCENARIO_LEADERLESS_NON_LEADER_PROGRESS: &str = "leaderless-non-leader-progress";
pub const SCENARIO_LEADERLESS_MISSING_EVIDENCE: &str = "leaderless-missing-evidence";
pub const SCENARIO_CONCURRENT_PROPOSAL_RESOLUTION: &str = "concurrent-proposal-resolution";
pub const SCENARIO_UNSAFE_PLACEMENT: &str = "unsafe-placement";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusPlacementInput {
    pub group_id: String,
    pub candidate_members: Vec<String>,
    pub admitted_members: Vec<String>,
    pub fault_domain_refs: Vec<String>,
    pub fault_domain_policy_ref: String,
    pub membership_refs: Vec<String>,
    pub placement_policy_refs: Vec<String>,
    pub majority_reachable: bool,
    pub latency_diagnostics: Vec<String>,
    pub denied_candidates: Vec<String>,
    pub refresh_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusPlacementReport {
    pub report_ref: String,
    pub decision: String,
    pub group_id: String,
    pub admitted_members: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusClaimBoundaryInput {
    pub group_ref: String,
    pub claim: String,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusClaimBoundaryReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub claim: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusSimulationInput {
    pub scenario: String,
    pub algorithm_profile: String,
    pub topology_ref: String,
    pub membership_refs: Vec<String>,
    pub fault_plan_ref: String,
    pub operation_ids: Vec<String>,
    pub connected_replicas: usize,
    pub proposer_ref: Option<String>,
    pub required_evidence_refs: Vec<String>,
    pub placement_ref: Option<String>,
    pub local_state_fresh: bool,
    pub requested_read_consistency: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusSimulationReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub scenario: String,
    pub final_state_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// The majority quorum of `member_count` replicas.
fn majority_count(member_count: usize) -> super::denial::Result<usize> {
    member_count
        .checked_div(MAJORITY_QUORUM_DIVISOR)
        .and_then(|value| value.checked_add(MAJORITY_QUORUM_OFFSET))
        .ok_or(super::denial::RegistryError::Denied("consensus majority quorum overflow"))
}
