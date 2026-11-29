//! Test-only production-admission sources: a synthetic declared environment, its exported policy,
//! and approvals signed by a test operator key. Production code has no approval builder, so these
//! synthetic values exist only under `cfg(test)`, and no test key is ever pinned.

use ed25519_dalek::Signer as _;

pub(crate) const ENVIRONMENT: &str = "synthetic-lan-3host";
pub(crate) const APPROVED_AT: u64 = 1_800_000_000;
pub(crate) const WINDOW: u64 = 2_592_000;
pub(crate) const EXPIRES_AT: u64 = APPROVED_AT + WINDOW;
pub(crate) const OPERATOR_ID: &str = "synthetic-test-operator";
const OPERATOR_SEED: [u8; 32] = [7; 32];
const OTHER_SEED: [u8; 32] = [8; 32];
pub(crate) const ADDRESSES: [[u8; 4]; 3] = [[192, 0, 2, 10], [192, 0, 2, 11], [192, 0, 2, 12]];

pub(crate) fn signing_key() -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&OPERATOR_SEED)
}

pub(crate) fn other_signing_key() -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&OTHER_SEED)
}

pub(crate) fn operator() -> super::super::ApprovalOperator {
    super::super::ApprovalOperator {
        operator_id: OPERATOR_ID.into(),
        public_key: signing_key().verifying_key(),
    }
}

pub(crate) fn node_id(index: usize) -> String {
    format!("node:synthetic-{index}")
}

pub(crate) fn declaration() -> serde_json::Value {
    let hosts = ADDRESSES
        .iter()
        .enumerate()
        .map(|(index, address)| {
            serde_json::json!({
                "member": format!("synthetic-{index}"),
                "node_id": node_id(index),
                "address": std::net::Ipv4Addr::from(*address).to_string(),
                "interface": "eth0",
                "peer_port": 7400,
                "client_port": 7600,
                "public_port": 7500,
                "hardware": "synthetic",
                "co_tenancy": [],
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "schema": super::super::DECLARATION_SCHEMA,
        "environment": ENVIRONMENT,
        "algorithm_profile": "raft",
        "profile_version": "live-raft-static-v1",
        "implementation_id": "live-raft-static-v1",
        "voters": 3,
        "hosts": hosts,
        "failure_model": {"crash-stop-and-restart": "synthetic"},
        "out_of_model": ["wan"],
        "approval_window_seconds": WINDOW,
    })
}

pub(crate) fn evidence() -> std::collections::BTreeMap<String, String> {
    molten_coordination_core::registry::PRODUCTION_EVIDENCE_CLASSES
        .iter()
        .map(|class| ((*class).to_owned(), crate::preserves_rail::content_ref_from_bytes(class.as_bytes())))
        .collect()
}

pub(crate) fn registration(failure_model_ref: &str) -> serde_json::Value {
    serde_json::json!({
        "environment_policies": [{
            "schema": "molten.consensus.engine-production-policy.v1",
            "policy_id": "synthetic-lan-policy",
            "algorithm_profile": "raft",
            "profile_version": "live-raft-static-v1",
            "implementation_id": "live-raft-static-v1",
            "environment": ENVIRONMENT,
            "failure_model_ref": failure_model_ref,
            "evidence": evidence(),
            "approval_window_seconds": WINDOW,
            "rollback_posture": "rollback-supported",
        }],
    })
}

pub(crate) fn policy_bytes() -> Vec<u8> {
    let declaration = super::super::parse_declaration(&declaration()).expect("synthetic declaration");
    let value = super::super::production_policy_value(&registration(&declaration.declaration_ref), ENVIRONMENT)
        .expect("synthetic policy");
    molten_preserves_core::writer::encode_canonical(&value)
}

/// The approval fields an operator signs; [`matching_approval`] binds them to the policy.
pub(crate) struct ApprovalFields {
    pub(crate) operator: String,
    pub(crate) policy_ref: String,
    pub(crate) descriptor_ref: String,
    pub(crate) environment: String,
    pub(crate) failure_model_ref: String,
    pub(crate) evidence_refs: Vec<String>,
    pub(crate) approved_at: u64,
    pub(crate) expires_at: u64,
}

pub(crate) fn matching_approval() -> ApprovalFields {
    let policy = molten_coordination_core::registry::parse_consensus_engine_production_policy(
        &super::super::canonical_value(&policy_bytes(), "policy").expect("canonical policy"),
    )
    .expect("synthetic policy parses");
    let registry = molten_coordination_core::registry::default_consensus_engine_registry().expect("registry");
    let descriptor = registry
        .entries
        .into_iter()
        .find(|entry| entry.implementation_id == "live-raft-static-v1")
        .expect("live raft registered");
    ApprovalFields {
        operator: OPERATOR_ID.into(),
        policy_ref: policy.policy_ref,
        descriptor_ref: descriptor.descriptor_ref,
        environment: ENVIRONMENT.into(),
        failure_model_ref: policy.failure_model_ref,
        evidence_refs: evidence().into_values().collect::<std::collections::BTreeSet<_>>().into_iter().collect(),
        approved_at: APPROVED_AT,
        expires_at: EXPIRES_AT,
    }
}

fn text(label: &str, value: &str) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::string(value)])
}

fn number(label: &str, value: u64) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::u64_value(value)])
}

pub(crate) fn approval_bytes(fields: &ApprovalFields) -> Vec<u8> {
    let value = molten_preserves_core::build::record("consensus-engine-operator-approval-v1", vec![
        molten_preserves_core::build::string("molten.consensus.engine-operator-approval.v1"),
        text("operator", &fields.operator),
        text("policy", &fields.policy_ref),
        text("descriptor", &fields.descriptor_ref),
        text("environment", &fields.environment),
        text("failure-model", &fields.failure_model_ref),
        molten_preserves_core::build::record("evidence", vec![molten_preserves_core::build::refs_sequence(
            &fields.evidence_refs,
        )]),
        number("approved-at", fields.approved_at),
        number("expires-at", fields.expires_at),
    ]);
    molten_preserves_core::writer::encode_canonical(&value)
}

pub(crate) fn signed(bytes: &[u8], key: &ed25519_dalek::SigningKey) -> super::super::SignedOperatorApproval {
    super::super::SignedOperatorApproval {
        schema: super::super::SIGNED_APPROVAL_SCHEMA.into(),
        operator_id: OPERATOR_ID.into(),
        approval_hex: hex::encode(bytes),
        signature_hex: hex::encode(key.sign(bytes).to_bytes()),
    }
}

pub(crate) fn files_with(fields: &ApprovalFields) -> super::super::AdmissionFiles {
    super::super::AdmissionFiles {
        environment: ENVIRONMENT.into(),
        policy_hex: hex::encode(policy_bytes()),
        declaration: declaration(),
        approval: signed(&approval_bytes(fields), &signing_key()),
    }
}

pub(crate) fn files() -> super::super::AdmissionFiles {
    files_with(&matching_approval())
}

/// A pinned admission inside the approval window.
pub(crate) fn pinned() -> super::super::PinnedProductionAdmission {
    let source = super::super::VerifiedAdmission::verify(files(), &operator()).expect("verified source");
    super::super::PinnedProductionAdmission::pin(source, APPROVED_AT + 1).expect("pinned admission")
}
