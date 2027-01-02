use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedWorld {
    pub world_ref: String,
    pub admitted: AdmittedSimulatedWorld,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub observation_ref: String,
    pub observation: SimulationObservation,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortEvent {
    pub event_ref: String,
    pub choice_position: u64,
    pub class: crate::fabric::FabricPortClass,
    pub port_id: String,
    pub request_ref: String,
    pub output_ref: String,
    pub fault: Option<SimulationFaultKind>,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub run_ref: String,
    pub world_ref: String,
    pub profile: SimulationClaimProfile,
    pub summary: SimulationRunSummary,
    pub observation_refs: Vec<String>,
    pub port_event_refs: Vec<String>,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReproBundle {
    pub bundle_ref: String,
    pub world_ref: String,
    pub run_ref: String,
    pub shrink_ref: Option<String>,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Differential {
    pub report_ref: String,
    pub simulation_profile_ref: String,
    pub live_profile_ref: String,
    pub shared_contract_ref: String,
    pub equivalent: bool,
    pub normalized_difference_refs: Vec<String>,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shrink {
    pub shrink_ref: String,
    pub original_world_ref: String,
    pub shrunk_world_ref: String,
    pub result: ShrinkResult,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimPromotion {
    pub decision_ref: String,
    pub current: SimulationClaimProfile,
    pub decision: ClaimPromotionDecision,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReadback {
    pub decision: String,
    pub profile: String,
    pub choice_count: u64,
    pub event_count: u64,
    pub invariant_count: u64,
    pub resource_units: u64,
    pub virtual_ticks: u64,
    pub world_ref: String,
    pub final_state_refs: Vec<String>,
    pub first_divergence: Option<String>,
    pub protocol: ProtocolStatus,
    pub run_ref: String,
}
