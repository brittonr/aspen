//! Test-only builders of environment policies and the decision helper.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::*;

pub(super) const ENVIRONMENT: &str = "synthetic-three-host-lan";

pub(super) struct PolicyFields<'a> {
    pub(super) profile_version: &'a str,
    pub(super) implementation_id: &'a str,
    pub(super) environment: &'a str,
    pub(super) source_binding_ref: String,
    pub(super) classes: &'a [&'a str],
}

pub(super) fn live_policy_fields() -> PolicyFields<'static> {
    PolicyFields {
        profile_version: CONSENSUS_PROFILE_VERSION_LIVE_RAFT,
        implementation_id: LIVE_RAFT_IMPLEMENTATION_ID,
        environment: ENVIRONMENT,
        source_binding_ref: source_binding(),
        classes: &PRODUCTION_EVIDENCE_CLASSES,
    }
}

/// The startup source binding the synthetic policy admits.
pub(super) fn source_binding() -> String {
    super::support::test_ref("evidenced-startup-source-binding")
}

/// Another runtime's startup source binding, such as an upgraded binary's.
pub(super) fn upgraded_source_binding() -> String {
    super::support::test_ref("upgraded-startup-source-binding")
}

pub(super) fn evidence_ref(class: &str) -> String {
    super::support::test_ref(&format!("accepted-{class}-evidence"))
}

fn field(label: &str, value: molten_preserves_core::model::PackedValue) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![value])
}

struct FieldTag<'a>(&'a str);

fn text(label: FieldTag<'_>, value: &str) -> molten_preserves_core::model::PackedValue {
    field(label.0, molten_preserves_core::build::string(value))
}

/// The policy's ten fields in order; tests drop or replace one to build malformed values.
pub(super) fn policy_columns(fields: &PolicyFields<'_>) -> Vec<molten_preserves_core::model::PackedValue> {
    vec![
        molten_preserves_core::build::string("molten.consensus.engine-production-policy.v2"),
        text(FieldTag("policy-id"), "synthetic-lan-policy"),
        text(FieldTag("profile"), CONSENSUS_PROFILE_RAFT),
        text(FieldTag("version"), fields.profile_version),
        text(FieldTag("implementation"), fields.implementation_id),
        text(FieldTag("environment"), fields.environment),
        text(FieldTag("failure-model"), &super::support::test_ref("crash-fault-minority-loss")),
        text(FieldTag("source-binding"), &fields.source_binding_ref),
        field(
            "evidence",
            molten_preserves_core::build::sequence(
                fields
                    .classes
                    .iter()
                    .map(|class| {
                        molten_preserves_core::build::record("evidence-class", vec![
                            molten_preserves_core::build::string(class),
                            molten_preserves_core::build::string(evidence_ref(class)),
                        ])
                    })
                    .collect(),
            ),
        ),
        text(FieldTag("rollback"), "rollback-supported"),
    ]
}

pub(super) fn policy_record(
    columns: Vec<molten_preserves_core::model::PackedValue>,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("consensus-engine-production-policy-v2", columns)
}

pub(super) fn policy_value(fields: &PolicyFields<'_>) -> molten_preserves_core::model::PackedValue {
    policy_record(policy_columns(fields))
}

pub(super) fn policy(fields: &PolicyFields<'_>) -> ConsensusEngineProductionPolicy {
    parse_consensus_engine_production_policy(&policy_value(fields)).expect("synthetic policy")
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
    source_binding_ref: Option<&str>,
) -> ConsensusEngineProductionAdmissionDecision {
    decide_consensus_engine_production_admission(&ConsensusEngineProductionAdmissionInput {
        descriptor,
        environment: ENVIRONMENT,
        policy,
        source_binding_ref,
    })
    .expect("production admission decision")
}
