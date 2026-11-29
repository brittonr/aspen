//! The consensus engine registry: engine descriptors, fail-closed admission, normalized engine
//! receipts, switchover receipts, engine-epoch fencing, conformance receipts, and the
//! environment-scoped production-admission decision.

// The fail-closed gates (admission, engine-epoch fencing, switchover, production admission) live
// under `gate/`; the live engine's registration and the production policy and approval parsers
// live under `production/`. Each module is mounted under a name its items do not repeat.
#[path = "descriptor.rs"]
mod catalog;
#[path = "conformance.rs"]
mod certification;
#[path = "gate/production.rs"]
mod clearance;
#[path = "production/live.rs"]
mod cohort;
#[path = "gate/epoch.rs"]
mod fencing;
#[path = "gate/switchover.rs"]
mod handover;
#[path = "gate/admission.rs"]
mod intake;
#[path = "production/quintet.rs"]
mod quintet;
#[path = "production/warrant.rs"]
mod sanction;
mod traits;
mod types;
#[path = "normalized.rs"]
mod uniform;

pub use catalog::default_consensus_engine_registry;
pub use catalog::default_raft_engine_descriptor;
pub use catalog::parse_consensus_engine_descriptor;
pub use catalog::parse_consensus_engine_registry;
pub use certification::consensus_engine_conformance_receipt;
pub use certification::parse_consensus_engine_conformance_receipt;
pub use certification::required_conformance_cases;
pub use clearance::decide_consensus_engine_production_admission;
pub use cohort::live_raft_engine_descriptor;
pub use fencing::consensus_engine_epoch_gate;
pub use fencing::parse_consensus_engine_epoch_gate;
pub use handover::consensus_engine_model_switchover_receipt;
pub use handover::consensus_engine_switchover_receipt;
pub use handover::parse_consensus_engine_switchover_receipt;
pub use intake::admit_consensus_engine;
pub use intake::consensus_engine_readback_summary;
pub use intake::parse_consensus_engine_admission_receipt;
pub use intake::resolve_control_registry_engine;
pub use intake::resolve_control_registry_model_engine;
pub use quintet::live_raft_five_voter_engine_descriptor;
pub use sanction::parse_consensus_engine_operator_approval;
pub use sanction::parse_consensus_engine_production_policy;
pub use traits::ConsensusEngineProposal;
pub use traits::ConsensusEngineRead;
pub use traits::ConsensusEngineReadback;
pub use traits::ConsensusEngineRecovery;
pub use traits::ConsensusEngineSnapshot;
pub use traits::ControlPlaneConsensusEngine;
pub use traits::RaftControlPlaneEngine;
pub use traits::unsupported_consensus_capability;
pub use types::ConsensusEngineAdmissionInput;
pub use types::ConsensusEngineAdmissionReceipt;
pub use types::ConsensusEngineConformanceInput;
pub use types::ConsensusEngineConformanceReceipt;
pub use types::ConsensusEngineDescriptor;
pub use types::ConsensusEngineEpochGateInput;
pub use types::ConsensusEngineEpochGateReceipt;
pub use types::ConsensusEngineOperatorApproval;
pub use types::ConsensusEngineProductionAdmissionDecision;
pub use types::ConsensusEngineProductionAdmissionInput;
pub use types::ConsensusEngineProductionPolicy;
pub use types::ConsensusEngineReceipt;
pub use types::ConsensusEngineRegistry;
pub use types::ConsensusEngineSwitchoverInput;
pub use types::ConsensusEngineSwitchoverReceipt;
pub use uniform::normalized_raft_commit_receipt_value;
pub use uniform::normalized_raft_read_receipt_value;
pub use uniform::parse_consensus_engine_receipt;

const CONSENSUS_ENGINE_REGISTRY_SCHEMA: &str = "molten.consensus.engine-registry.v1";
const CONSENSUS_ENGINE_DESCRIPTOR_SCHEMA: &str = "molten.consensus.engine-descriptor.v1";
const CONSENSUS_ENGINE_ADMISSION_RECEIPT_SCHEMA: &str = "molten.consensus.engine-admission-receipt.v1";
const CONSENSUS_ENGINE_RECEIPT_SCHEMA: &str = "molten.consensus.engine-receipt.v1";
const CONSENSUS_ENGINE_SWITCHOVER_RECEIPT_SCHEMA: &str = "molten.consensus.engine-switchover-receipt.v1";
const CONSENSUS_ENGINE_EPOCH_GATE_SCHEMA: &str = "molten.consensus.engine-epoch-gate.v1";
const CONSENSUS_ENGINE_CONFORMANCE_RECEIPT_SCHEMA: &str = "molten.consensus.engine-conformance-receipt.v1";
const CONSENSUS_ENGINE_PRODUCTION_POLICY_SCHEMA: &str = "molten.consensus.engine-production-policy.v1";
const CONSENSUS_ENGINE_OPERATOR_APPROVAL_SCHEMA: &str = "molten.consensus.engine-operator-approval.v1";
const CONSENSUS_ENGINE_PRODUCTION_DECISION_SCHEMA: &str = "molten.consensus.engine-production-admission-decision.v1";

const CONSENSUS_ENGINE_REGISTRY_FIELD_COUNT: u64 = 3;
const CONSENSUS_ENGINE_DESCRIPTOR_FIELD_COUNT: u64 = 13;
const CONSENSUS_ENGINE_ADMISSION_FIELD_COUNT: u64 = 12;
const CONSENSUS_ENGINE_RECEIPT_FIELD_COUNT: u64 = 13;
const CONSENSUS_ENGINE_SWITCHOVER_FIELD_COUNT: u64 = 16;
const CONSENSUS_ENGINE_EPOCH_GATE_FIELD_COUNT: u64 = 10;
const CONSENSUS_ENGINE_CONFORMANCE_FIELD_COUNT: u64 = 11;
const CONSENSUS_ENGINE_PRODUCTION_POLICY_FIELD_COUNT: u64 = 10;
const CONSENSUS_ENGINE_OPERATOR_APPROVAL_FIELD_COUNT: u64 = 9;
pub const DEFAULT_CONSENSUS_ENGINE_REGISTRY_LEN: usize = 4;

/// The distributed evidence classes production admission requires of a live engine; an
/// environment policy binds one accepted evidence ref to each.
pub const PRODUCTION_EVIDENCE_CLASSES: [&str; 14] = [
    "separate-process-identity",
    "separate-durable-namespaces",
    "admitted-live-transport",
    "quorum-formation-and-loss",
    "elections",
    "commit",
    "read-currentness",
    "crash-and-restart",
    "durable-recovery",
    "snapshot-catch-up",
    "stale-epoch-fencing",
    "placement-and-membership",
    "bounded-resources",
    "operator-recovery",
];

pub const INITIAL_CONSENSUS_ENGINE_EPOCH: u64 = 1;
pub const NEXT_CONSENSUS_ENGINE_EPOCH_STEP: u64 = 1;

pub const CONSENSUS_ENVIRONMENT_PRODUCTION: &str = "production";
pub const CONSENSUS_ENVIRONMENT_MODEL: &str = "model";
const ENGINE_STATUS_DISABLED: &str = "disabled";
pub const ENGINE_DECISION_PASS: &str = "pass";
pub const ENGINE_DECISION_DENY: &str = "deny";

pub const ENGINE_CAPABILITY_PROPOSAL: &str = "proposal";
pub const ENGINE_CAPABILITY_LINEARIZABLE_READ: &str = "linearizable-read";
pub const ENGINE_CAPABILITY_LOCAL_COMMITTED_READ: &str = "local-committed-read";
pub const ENGINE_CAPABILITY_LOCAL_STALE_READ: &str = "local-stale-read";
pub const ENGINE_CAPABILITY_SNAPSHOT: &str = "snapshot";
pub const ENGINE_CAPABILITY_RECOVERY: &str = "recovery";
pub const ENGINE_CAPABILITY_MEMBERSHIP_CONFIG: &str = "membership-config-transition";
pub const ENGINE_CAPABILITY_PLACEMENT_VALIDATION: &str = "placement-validation";
pub const ENGINE_CAPABILITY_READBACK_SUMMARY: &str = "readback-summary";
pub const ENGINE_CAPABILITY_SWITCHOVER: &str = "switchover-plan";

const CURRENTNESS_CLASS_LOCAL_COMMIT: &str = "local-committed-state";
const MEMBERSHIP_CAPABILITY_JOINT_CONSENSUS: &str = "joint-consensus-reviewed";
const MEMBERSHIP_CAPABILITY_DENY_UNSUPPORTED: &str = "deny-unsupported-transition";

pub const NORMALIZED_RECEIPT_KIND_COMMIT: &str = "commit";
pub const NORMALIZED_RECEIPT_KIND_READ: &str = "read";

pub const CONFORMANCE_CASE_PROPOSAL: &str = "proposal";
pub const CONFORMANCE_CASE_DUPLICATE_DENIAL: &str = "duplicate-operation-denial";
pub const CONFORMANCE_CASE_LINEARIZABLE_READ: &str = "linearizable-read-freshness";
pub const CONFORMANCE_CASE_LOCAL_STALE_READ: &str = "local-stale-classification";
pub const CONFORMANCE_CASE_SNAPSHOT_RECOVERY: &str = "snapshot-recovery";
pub const CONFORMANCE_CASE_MEMBERSHIP_DENIAL: &str = "membership-config-transition-denial";
pub const CONFORMANCE_CASE_CANONICAL_REPLAY: &str = "canonical-replay";
pub const CONFORMANCE_CASE_NORMALIZED_RECEIPT: &str = "normalized-receipt-shape";

const SUPPORTED_SWITCHOVER_ROLLBACK_POSTURES: &[&str] = &["rollback-supported", "rollback-denied-with-review"];

/// `pass` when `is_pass`, otherwise `deny`.
fn pass_or_deny(is_pass: bool) -> &'static str {
    if is_pass {
        ENGINE_DECISION_PASS
    } else {
        ENGINE_DECISION_DENY
    }
}
