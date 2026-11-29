//! Test-only builders of environment policies and operator approvals. The crate has no builder for
//! either, so these synthetic values exist only under `cfg(test)`.

use crate::roster::*;

pub(super) const ENVIRONMENT: &str = "synthetic-three-host-lan";
pub(super) const APPROVED_AT: u64 = 1_000;
pub(super) const EXPIRES_AT: u64 = 2_000;
pub(super) const APPROVAL_WINDOW: u64 = 1_000;

pub(super) struct PolicyFields<'a> {
    pub(super) profile_version: &'a str,
    pub(super) implementation_id: &'a str,
    pub(super) environment: &'a str,
    pub(super) classes: &'a [&'a str],
    pub(super) approval_window: u64,
}

pub(super) fn live_policy_fields() -> PolicyFields<'static> {
    PolicyFields {
        profile_version: CONSENSUS_PROFILE_VERSION_LIVE_RAFT,
        implementation_id: LIVE_RAFT_IMPLEMENTATION_ID,
        environment: ENVIRONMENT,
        classes: &PRODUCTION_EVIDENCE_CLASSES,
        approval_window: APPROVAL_WINDOW,
    }
}

pub(super) fn evidence_ref(class: &str) -> String {
    super::support::test_ref(&format!("accepted-{class}-evidence"))
}

fn field(label: &str, value: molten_preserves_core::model::PackedValue) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![value])
}

fn text(label: &str, value: &str) -> molten_preserves_core::model::PackedValue {
    field(label, molten_preserves_core::build::string(value))
}

pub(super) fn policy_value(fields: &PolicyFields<'_>) -> molten_preserves_core::model::PackedValue {
    let evidence = fields
        .classes
        .iter()
        .map(|class| {
            molten_preserves_core::build::record("evidence-class", vec![
                molten_preserves_core::build::string(class),
                molten_preserves_core::build::string(evidence_ref(class)),
            ])
        })
        .collect();
    molten_preserves_core::build::record("consensus-engine-production-policy-v1", vec![
        molten_preserves_core::build::string("molten.consensus.engine-production-policy.v1"),
        text("policy-id", "synthetic-lan-policy"),
        text("profile", CONSENSUS_PROFILE_RAFT),
        text("version", fields.profile_version),
        text("implementation", fields.implementation_id),
        text("environment", fields.environment),
        text("failure-model", &super::support::test_ref("crash-fault-minority-loss")),
        field("evidence", molten_preserves_core::build::sequence(evidence)),
        field("approval-window", molten_preserves_core::build::u64_value(fields.approval_window)),
        text("rollback", "rollback-supported"),
    ])
}

pub(super) fn policy(fields: &PolicyFields<'_>) -> ConsensusEngineProductionPolicy {
    parse_consensus_engine_production_policy(&policy_value(fields)).expect("synthetic policy")
}

pub(super) struct ApprovalFields {
    pub(super) policy_ref: String,
    pub(super) descriptor_ref: String,
    pub(super) environment: String,
    pub(super) failure_model_ref: String,
    pub(super) evidence_refs: Vec<String>,
    pub(super) approved_at: u64,
    pub(super) expires_at: u64,
}

/// Approval fields matching `policy` and `descriptor` exactly.
pub(super) fn matching_approval_fields(
    policy: &ConsensusEngineProductionPolicy,
    descriptor: &ConsensusEngineDescriptor,
) -> ApprovalFields {
    ApprovalFields {
        policy_ref: policy.policy_ref.clone(),
        descriptor_ref: descriptor.descriptor_ref.clone(),
        environment: policy.environment.clone(),
        failure_model_ref: policy.failure_model_ref.clone(),
        evidence_refs: policy
            .evidence
            .values()
            .cloned()
            .collect::<alloc::collections::BTreeSet<_>>()
            .into_iter()
            .collect(),
        approved_at: APPROVED_AT,
        expires_at: EXPIRES_AT,
    }
}

pub(super) fn approval_value(fields: &ApprovalFields) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("consensus-engine-operator-approval-v1", vec![
        molten_preserves_core::build::string("molten.consensus.engine-operator-approval.v1"),
        text("operator", "synthetic-test-operator"),
        text("policy", &fields.policy_ref),
        text("descriptor", &fields.descriptor_ref),
        text("environment", &fields.environment),
        text("failure-model", &fields.failure_model_ref),
        field("evidence", molten_preserves_core::build::refs_sequence(&fields.evidence_refs)),
        field("approved-at", molten_preserves_core::build::u64_value(fields.approved_at)),
        field("expires-at", molten_preserves_core::build::u64_value(fields.expires_at)),
    ])
}

pub(super) fn approval(fields: &ApprovalFields) -> ConsensusEngineOperatorApproval {
    parse_consensus_engine_operator_approval(&approval_value(fields)).expect("synthetic approval")
}

pub(super) fn live_descriptor() -> ConsensusEngineDescriptor {
    let registry = default_consensus_engine_registry().expect("engine registry");
    registry
        .entries
        .into_iter()
        .find(|entry| entry.profile_version == CONSENSUS_PROFILE_VERSION_LIVE_RAFT)
        .expect("live raft registered")
}

pub(super) fn decide(
    descriptor: &ConsensusEngineDescriptor,
    policy: Option<&ConsensusEngineProductionPolicy>,
    approval: Option<&ConsensusEngineOperatorApproval>,
    evaluated_at: Option<u64>,
) -> ConsensusEngineProductionAdmissionDecision {
    decide_consensus_engine_production_admission(&ConsensusEngineProductionAdmissionInput {
        descriptor,
        environment: ENVIRONMENT,
        policy,
        approval,
        evaluated_at,
    })
    .expect("production admission decision")
}
