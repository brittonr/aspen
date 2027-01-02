//! The typed protocol facade: generation receipts that bind a generated facade to an admitted
//! install, sans-I/O facade transitions, and role-scoped payload access. A facade receipt is
//! evidence, never authority.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod guard;
mod transitions;

pub use guard::*;
pub use transitions::*;

use super::wire::*;

type Value = molten_preserves_core::model::PackedValue;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;

const PROTOCOL_FACADE_GENERATION_RECEIPT_SCHEMA: &str = "molten.protocol.facade-generation-receipt.v1";
const PROTOCOL_FACADE_GENERATION_RECEIPT_FIELDS: u64 = 13;

mod disclaimers {
    pub const FACADE_NON_CLAIM_AUTHORITY: &str = "no-authority-grant";
    pub const FACADE_NON_CLAIM_POLICY: &str = "no-policy-admission";
    pub const FACADE_NON_CLAIM_RESOURCE: &str = "no-resource-grant";
    pub const FACADE_NON_CLAIM_PROVENANCE: &str = "no-provenance-approval";
    pub const FACADE_NON_CLAIM_TRANSPORT: &str = "no-transport-trust";
    pub const FACADE_NON_CLAIM_CHORUS: &str = "no-chorus-compatibility";
    pub const FACADE_NON_CLAIM_JSON: &str = "no-serde-json-protocol-identity";
}

pub use self::disclaimers::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeGenerationInput {
    pub install_receipt: Value,
    pub generator_ref: String,
    pub artifact_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeGenerationReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub manifest_ref: String,
    pub install_ref: String,
    pub role_registry_ref: String,
    pub label_registry_ref: String,
    pub payload_registry_ref: String,
    pub endpoint_refs: Vec<String>,
    pub generator_ref: String,
    pub artifact_ref: String,
    pub diagnostics: Vec<String>,
    pub non_claims: Vec<String>,
    pub value: Value,
}

/// Binds a generated facade artifact to the install receipt, its registries, and its endpoints.
pub fn generate_facade_receipt(input: FacadeGenerationInput) -> Result<FacadeGenerationReceipt> {
    crate::rules::require_ref(
        &input.generator_ref,
        molten_preserves_core::view::FieldLabel("protocol facade generator ref"),
    )?;
    crate::rules::require_ref(
        &input.artifact_ref,
        molten_preserves_core::view::FieldLabel("protocol facade artifact ref"),
    )?;
    let install = super::admit::parse_install_receipt(&input.install_receipt)?;
    let registries = &install.registries;
    let role_registry_ref = canonical_hash(&super::admit::registry_value("role-registry", &registries.roles));
    let label_registry_ref = canonical_hash(&super::admit::registry_value("label-registry", &registries.labels));
    let payload_registry_ref = canonical_hash(&super::admit::registry_value("payload-registry", &registries.payloads));
    let endpoint_refs = install_endpoint_refs(&install);
    let mut diagnostics = Vec::with_capacity(2);
    if install.decision != "pass" {
        diagnostics.push("protocol facade generation requires a passing projectability install receipt".to_string());
    }
    if endpoint_refs.is_empty() {
        diagnostics.push("protocol facade generation requires projected endpoint refs".to_string());
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let facts = GenerationFacts {
        decision: decision.to_string(),
        manifest_ref: install.manifest.manifest_ref,
        install_ref: install.receipt_ref,
        role_registry_ref,
        label_registry_ref,
        payload_registry_ref,
        endpoint_refs,
        generator_ref: input.generator_ref,
        artifact_ref: input.artifact_ref,
        diagnostics,
        non_claims: facade_non_claims(),
    };
    let value = generation_receipt_value(&facts)?;
    debug_assert_eq!(facts.decision == "pass", facts.diagnostics.is_empty());
    debug_assert!(!facts.non_claims.is_empty());
    Ok(FacadeGenerationReceipt {
        receipt_ref: canonical_hash(&value),
        decision: facts.decision,
        manifest_ref: facts.manifest_ref,
        install_ref: facts.install_ref,
        role_registry_ref: facts.role_registry_ref,
        label_registry_ref: facts.label_registry_ref,
        payload_registry_ref: facts.payload_registry_ref,
        endpoint_refs: facts.endpoint_refs,
        generator_ref: facts.generator_ref,
        artifact_ref: facts.artifact_ref,
        diagnostics: facts.diagnostics,
        non_claims: facts.non_claims,
        value,
    })
}

/// The facts a generation receipt binds, before its canonical value exists.
struct GenerationFacts {
    decision: String,
    manifest_ref: String,
    install_ref: String,
    role_registry_ref: String,
    label_registry_ref: String,
    payload_registry_ref: String,
    endpoint_refs: Vec<String>,
    generator_ref: String,
    artifact_ref: String,
    diagnostics: Vec<String>,
    non_claims: Vec<String>,
}

pub fn parse_facade_generation_receipt(value: &Value) -> Result<FacadeGenerationReceipt> {
    let fields = simple_record(
        value,
        molten_preserves_core::view::FieldLabel("protocol-facade-generation-receipt-v1"),
        PROTOCOL_FACADE_GENERATION_RECEIPT_FIELDS,
        "expected <protocol-facade-generation-receipt-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        PROTOCOL_FACADE_GENERATION_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("protocol facade generation schema"),
    )?;
    let checks = parse_checks(&fields[12])?;
    require_check(
        &checks,
        "facade-non-authority",
        molten_preserves_core::view::FieldLabel("protocol facade generation receipt"),
    )?;
    require_check(
        &checks,
        "no-chorus-compatibility",
        molten_preserves_core::view::FieldLabel("protocol facade generation receipt"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    crate::rules::validate_gate_decision(
        &decision,
        molten_preserves_core::view::FieldLabel("protocol facade generation decision"),
    )?;
    let endpoint_refs = parse_ref_sequence(&fields[7], "endpoints")?;
    debug_assert_eq!(fields.len(), usize::try_from(PROTOCOL_FACADE_GENERATION_RECEIPT_FIELDS).unwrap_or(13));
    debug_assert!(!decision.is_empty());
    Ok(FacadeGenerationReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        manifest_ref: record_ref(&fields[2], "manifest")?,
        install_ref: record_ref(&fields[3], "install")?,
        role_registry_ref: record_ref(&fields[4], "role-registry")?,
        label_registry_ref: record_ref(&fields[5], "label-registry")?,
        payload_registry_ref: record_ref(&fields[6], "payload-registry")?,
        endpoint_refs,
        generator_ref: record_ref(&fields[8], "generator")?,
        artifact_ref: record_ref(&fields[9], "artifact")?,
        diagnostics: parse_string_sequence(&fields[10], "diagnostics")?,
        non_claims: parse_string_sequence(&fields[11], "non-claims")?,
        value: value.clone(),
    })
}

/// The endpoint refs of an install receipt, in role order.
pub fn install_endpoint_refs(install: &super::kinds::InstallReceipt) -> Vec<String> {
    install.endpoints.iter().map(|endpoint| endpoint.endpoint_ref.clone()).collect()
}

fn generation_receipt_value(receipt: &GenerationFacts) -> Result<Value> {
    crate::rules::validate_gate_decision(
        &receipt.decision,
        molten_preserves_core::view::FieldLabel("protocol facade generation receipt decision"),
    )?;
    crate::rules::require_ref(
        &receipt.manifest_ref,
        molten_preserves_core::view::FieldLabel("protocol facade manifest ref"),
    )?;
    crate::rules::require_ref(
        &receipt.install_ref,
        molten_preserves_core::view::FieldLabel("protocol facade install ref"),
    )?;
    crate::rules::require_ref(
        &receipt.role_registry_ref,
        molten_preserves_core::view::FieldLabel("protocol facade role registry ref"),
    )?;
    crate::rules::require_ref(
        &receipt.label_registry_ref,
        molten_preserves_core::view::FieldLabel("protocol facade label registry ref"),
    )?;
    crate::rules::require_ref(
        &receipt.payload_registry_ref,
        molten_preserves_core::view::FieldLabel("protocol facade payload registry ref"),
    )?;
    crate::rules::validate_refs(&receipt.endpoint_refs, "protocol facade endpoint ref")?;
    crate::rules::require_ref(
        &receipt.generator_ref,
        molten_preserves_core::view::FieldLabel("protocol facade generator ref"),
    )?;
    crate::rules::require_ref(
        &receipt.artifact_ref,
        molten_preserves_core::view::FieldLabel("protocol facade artifact ref"),
    )?;
    crate::rules::ensure_count_at_most(
        crate::rules::CountBound {
            actual: receipt.non_claims.len(),
            maximum: crate::rules::MAX_PROTOCOL_ITEMS,
        },
        "protocol facade non-claims",
    )?;
    for non_claim in &receipt.non_claims {
        crate::rules::validate_name(non_claim, molten_preserves_core::view::FieldLabel("protocol facade non-claim"))?;
    }
    debug_assert!(receipt.non_claims.len() <= crate::rules::MAX_PROTOCOL_ITEMS);
    debug_assert!(!receipt.manifest_ref.is_empty());
    Ok(record("protocol-facade-generation-receipt-v1", vec![
        string(PROTOCOL_FACADE_GENERATION_RECEIPT_SCHEMA),
        record("decision", vec![string(&receipt.decision)]),
        record("manifest", vec![string(&receipt.manifest_ref)]),
        record("install", vec![string(&receipt.install_ref)]),
        record("role-registry", vec![string(&receipt.role_registry_ref)]),
        record("label-registry", vec![string(&receipt.label_registry_ref)]),
        record("payload-registry", vec![string(&receipt.payload_registry_ref)]),
        record("endpoints", vec![refs_sequence(&receipt.endpoint_refs)]),
        record("generator", vec![string(&receipt.generator_ref)]),
        record("artifact", vec![string(&receipt.artifact_ref)]),
        record("diagnostics", vec![strings_sequence(&receipt.diagnostics)]),
        record("non-claims", vec![strings_sequence(&receipt.non_claims)]),
        record("checks", vec![sequence(generation_checks(&receipt.decision))]),
    ]))
}

fn generation_checks(decision: &str) -> Vec<Value> {
    let admitted = pass_fail(decision == "pass");
    [
        ("admitted-manifest", admitted),
        ("projected-endpoint-binding", admitted),
        ("install-receipt-binding", admitted),
        ("facade-non-authority", "pass"),
        ("no-transport-trust", "pass"),
        ("no-serde-json-protocol-identity", "pass"),
        ("no-chorus-compatibility", "pass"),
    ]
    .iter()
    .map(|(name, status)| record("check", vec![string(name), string(status)]))
    .collect()
}

fn facade_non_claims() -> Vec<String> {
    [
        FACADE_NON_CLAIM_AUTHORITY,
        FACADE_NON_CLAIM_POLICY,
        FACADE_NON_CLAIM_RESOURCE,
        FACADE_NON_CLAIM_PROVENANCE,
        FACADE_NON_CLAIM_TRANSPORT,
        FACADE_NON_CLAIM_CHORUS,
        FACADE_NON_CLAIM_JSON,
    ]
    .iter()
    .map(ToString::to_string)
    .collect()
}

pub(crate) fn pass_fail(passed: bool) -> &'static str {
    if passed { "pass" } else { "fail" }
}
