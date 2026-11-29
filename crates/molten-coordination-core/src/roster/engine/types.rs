//! Engine descriptors, the engine registry, and the inputs and receipts of admission, switchover,
//! epoch fencing and conformance.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineDescriptor {
    pub descriptor_ref: String,
    pub profile_id: String,
    pub profile_version: String,
    pub implementation_id: String,
    pub enabled: bool,
    pub supported_read_consistency_modes: Vec<String>,
    pub capabilities: Vec<String>,
    pub currentness_evidence_classes: Vec<String>,
    pub membership_capabilities: Vec<String>,
    pub production_admission_status: String,
    pub required_evidence_refs: Vec<String>,
    pub conformance_receipt_refs: Vec<String>,
    pub caveats: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineRegistry {
    pub registry_ref: String,
    pub entries: Vec<ConsensusEngineDescriptor>,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineAdmissionInput {
    pub algorithm_profile: String,
    pub profile_version: String,
    pub requested_environment: String,
    pub requested_read_consistency: String,
    pub required_capabilities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineAdmissionReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub descriptor: Option<ConsensusEngineDescriptor>,
    pub diagnostics: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub receipt_kind: String,
    pub engine_profile: String,
    pub profile_version: String,
    pub engine_epoch: u64,
    pub state_ref: Option<String>,
    pub source_receipt_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineSwitchoverInput {
    pub source_profile: String,
    pub source_version: String,
    pub target_profile: String,
    pub target_version: String,
    pub active_engine_epoch: u64,
    pub target_engine_epoch: u64,
    pub source_state_ref: String,
    pub target_bootstrap_state_ref: String,
    pub membership_refs: Vec<String>,
    pub placement_refs: Vec<String>,
    pub replay_conformance_refs: Vec<String>,
    pub currentness_evidence_refs: Vec<String>,
    pub operator_approval_refs: Vec<String>,
    pub rollback_posture: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineSwitchoverReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub source_profile: String,
    pub target_profile: String,
    pub target_engine_epoch: u64,
    pub diagnostics: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineEpochGateInput {
    pub operation: String,
    pub active_profile: String,
    pub active_engine_epoch: u64,
    pub presented_profile: String,
    pub presented_engine_epoch: u64,
    pub activation_receipt_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineEpochGateReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineConformanceInput {
    pub algorithm_profile: String,
    pub profile_version: String,
    pub fixture_id: String,
    pub passed_cases: Vec<String>,
    pub expected_state_ref: String,
    pub actual_state_ref: String,
    pub normalized_receipt_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineConformanceReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub fixture_id: String,
    pub diagnostics: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

/// One declared environment's production-admission policy for an exact engine implementation: the
/// failure model, one accepted evidence ref per required evidence class, the longest operator
/// approval window it honours, and the rollback posture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineProductionPolicy {
    pub policy_ref: String,
    pub policy_id: String,
    pub algorithm_profile: String,
    pub profile_version: String,
    pub implementation_id: String,
    pub environment: String,
    pub failure_model_ref: String,
    /// Evidence class to the accepted evidence ref bound for it.
    pub evidence: alloc::collections::BTreeMap<String, String>,
    pub max_approval_seconds: u64,
    pub rollback_posture: String,
    pub value: molten_preserves_core::model::PackedValue,
}

/// An operator's approval of one environment policy for one exact engine descriptor, valid from
/// `approved_at` until before `expires_at` (Unix seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineOperatorApproval {
    pub approval_ref: String,
    pub operator_id: String,
    pub policy_ref: String,
    pub descriptor_ref: String,
    pub environment: String,
    pub failure_model_ref: String,
    /// The evidence refs the operator reviewed, sorted and unique.
    pub evidence_refs: Vec<String>,
    pub approved_at: u64,
    pub expires_at: u64,
    pub value: molten_preserves_core::model::PackedValue,
}

/// The inputs of one production-admission decision. A missing policy or approval denies, and so
/// does a missing evaluation time, without which no approval window can be checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsensusEngineProductionAdmissionInput<'a> {
    pub descriptor: &'a ConsensusEngineDescriptor,
    pub environment: &'a str,
    pub policy: Option<&'a ConsensusEngineProductionPolicy>,
    pub approval: Option<&'a ConsensusEngineOperatorApproval>,
    /// Unix seconds.
    pub evaluated_at: Option<u64>,
}

/// The production-admission decision receipt for one exact engine descriptor in one environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsensusEngineProductionAdmissionDecision {
    pub receipt_ref: String,
    pub decision: String,
    pub descriptor_ref: String,
    pub environment: String,
    pub policy_ref: Option<String>,
    pub approval_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

impl ConsensusEngineProductionAdmissionDecision {
    /// Whether this receipt admits production, for its environment alone.
    pub fn is_admitted(&self) -> bool {
        self.decision == super::ENGINE_DECISION_PASS
    }
}
