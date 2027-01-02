//! The consensus engine registry: engine descriptors, fail-closed admission, normalized engine
//! receipts, switchover receipts, engine-epoch fencing, conformance receipts, and the
//! environment-scoped production-admission decision.

// The fail-closed gates (admission, engine-epoch fencing, switchover, production admission) live
// under `gate/`; the live engine's registration and the production policy parser
// live under `production/`. Each module is mounted under a name its items do not repeat.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod catalog;
#[path = "gate/certification.rs"]
mod certification;
#[path = "gate/clearance.rs"]
mod clearance;
#[path = "production/cohort.rs"]
mod cohort;
#[path = "gate/fencing.rs"]
mod fencing;
#[path = "gate/handover.rs"]
mod handover;
mod intake;
#[path = "production/quintet.rs"]
mod quintet;
#[path = "production/sanction.rs"]
mod sanction;
mod traits;
mod types;
mod uniform;

mod ops {
    pub use super::catalog::*;
    pub use super::certification::*;
    pub use super::clearance::*;
    pub use super::cohort::*;
    pub use super::fencing::*;
    pub use super::handover::*;
    pub use super::intake::*;
    pub use super::quintet::*;
    pub use super::sanction::*;
    pub use super::uniform::*;
}

mod base_consts {
    pub const DEFAULT_CONSENSUS_ENGINE_REGISTRY_LEN: usize = 4;

    /// The distributed evidence classes production admission requires of a live engine; an
    /// environment policy binds one accepted evidence ref to each.
    // r[impl molten.fabric_consistency.production_disk_loss_evidence]
    pub const PRODUCTION_EVIDENCE_CLASSES: [&str; 15] = [
        "separate-process-identity",
        "separate-durable-namespaces",
        "admitted-live-transport",
        "quorum-formation-and-loss",
        "elections",
        "commit",
        "read-currentness",
        "crash-and-restart",
        "durable-recovery",
        "single-member-disk-loss",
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
    pub const ENGINE_DECISION_PASS: &str = "pass";
    pub const ENGINE_DECISION_DENY: &str = "deny";

    pub const NORMALIZED_RECEIPT_KIND_COMMIT: &str = "commit";
    pub const NORMALIZED_RECEIPT_KIND_READ: &str = "read";
}

mod cap_consts {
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
}

mod suite_consts {
    pub const CONFORMANCE_CASE_PROPOSAL: &str = "proposal";
    pub const CONFORMANCE_CASE_DUPLICATE_DENIAL: &str = "duplicate-operation-denial";
    pub const CONFORMANCE_CASE_LINEARIZABLE_READ: &str = "linearizable-read-freshness";
    pub const CONFORMANCE_CASE_LOCAL_STALE_READ: &str = "local-stale-classification";
    pub const CONFORMANCE_CASE_SNAPSHOT_RECOVERY: &str = "snapshot-recovery";
    pub const CONFORMANCE_CASE_MEMBERSHIP_DENIAL: &str = "membership-config-transition-denial";
    pub const CONFORMANCE_CASE_CANONICAL_REPLAY: &str = "canonical-replay";
    pub const CONFORMANCE_CASE_NORMALIZED_RECEIPT: &str = "normalized-receipt-shape";
}

pub(super) mod shapes {
    pub use super::base_consts::*;
    pub use super::cap_consts::*;
    pub use super::suite_consts::*;
    pub use super::traits::ConsensusEngineProposal;
    pub use super::traits::ConsensusEngineRead;
    pub use super::traits::ConsensusEngineReadback;
    pub use super::traits::ConsensusEngineRecovery;
    pub use super::traits::ConsensusEngineSnapshot;
    pub use super::traits::ControlPlaneConsensusEngine;
    pub use super::traits::RaftControlPlaneEngine;
    pub use super::traits::UnsupportedCapabilityInput;
    pub use super::types::*;
}

pub(super) mod passthrough {
    pub use super::certification::required_conformance_cases;
    pub use super::clearance::decide_consensus_engine_production_admission;
    pub use super::cohort::live_raft_engine_descriptor;
    pub use super::intake::consensus_engine_readback_summary;
    pub use super::quintet::live_raft_five_voter_engine_descriptor;
    pub use super::sanction::parse_consensus_engine_production_policy;
}

pub use self::base_consts::*;
pub use self::cap_consts::*;
pub use self::ops::*;
pub use self::suite_consts::*;
pub use self::traits::*;
pub use self::types::*;

const CONSENSUS_ENGINE_REGISTRY_SCHEMA: &str = "molten.consensus.engine-registry.v1";
const CONSENSUS_ENGINE_DESCRIPTOR_SCHEMA: &str = "molten.consensus.engine-descriptor.v1";
const CONSENSUS_ENGINE_ADMISSION_RECEIPT_SCHEMA: &str = "molten.consensus.engine-admission-receipt.v1";
const CONSENSUS_ENGINE_RECEIPT_SCHEMA: &str = "molten.consensus.engine-receipt.v1";
const CONSENSUS_ENGINE_SWITCHOVER_RECEIPT_SCHEMA: &str = "molten.consensus.engine-switchover-receipt.v1";
const CONSENSUS_ENGINE_EPOCH_GATE_SCHEMA: &str = "molten.consensus.engine-epoch-gate.v1";
const CONSENSUS_ENGINE_CONFORMANCE_RECEIPT_SCHEMA: &str = "molten.consensus.engine-conformance-receipt.v1";
const CONSENSUS_ENGINE_PRODUCTION_POLICY_SCHEMA: &str = "molten.consensus.engine-production-policy.v2";
const CONSENSUS_ENGINE_PRODUCTION_DECISION_SCHEMA: &str = "molten.consensus.engine-production-admission-decision.v2";

const CONSENSUS_ENGINE_REGISTRY_FIELD_COUNT: u64 = 3;
const CONSENSUS_ENGINE_DESCRIPTOR_FIELD_COUNT: u64 = 13;
const CONSENSUS_ENGINE_ADMISSION_FIELD_COUNT: u64 = 12;
const CONSENSUS_ENGINE_RECEIPT_FIELD_COUNT: u64 = 13;
const CONSENSUS_ENGINE_SWITCHOVER_FIELD_COUNT: u64 = 16;
const CONSENSUS_ENGINE_EPOCH_GATE_FIELD_COUNT: u64 = 10;
const CONSENSUS_ENGINE_CONFORMANCE_FIELD_COUNT: u64 = 11;
const CONSENSUS_ENGINE_PRODUCTION_POLICY_FIELD_COUNT: u64 = 10;

const ENGINE_STATUS_DISABLED: &str = "disabled";
const CURRENTNESS_CLASS_LOCAL_COMMIT: &str = "local-committed-state";
const MEMBERSHIP_CAPABILITY_JOINT_CONSENSUS: &str = "joint-consensus-reviewed";
const MEMBERSHIP_CAPABILITY_DENY_UNSUPPORTED: &str = "deny-unsupported-transition";
const SUPPORTED_SWITCHOVER_ROLLBACK_POSTURES: &[&str] = &["rollback-supported", "rollback-denied-with-review"];

/// `pass` when `is_pass`, otherwise `deny`.
fn pass_or_deny(is_pass: bool) -> &'static str {
    if is_pass {
        ENGINE_DECISION_PASS
    } else {
        ENGINE_DECISION_DENY
    }
}
