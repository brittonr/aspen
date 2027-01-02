//! Decrypt receipts: decryption admitted only with a passing reveal receipt and a matching
//! commitment. An encrypted reference alone is never authority.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::rules::*;

const PASS_CHECKS: [&str; 4] = [
    "authorized-decrypt",
    "reveal-receipt-bound",
    "commitment-match",
    "effect-handle-bound",
];
const DENY_CHECKS: [&str; 4] = [
    "deny-without-reveal",
    "no-plaintext-on-deny",
    "ciphertext-not-authority",
    "audit-receipt",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecryptReceiptInput {
    pub encrypted_ref: String,
    pub requester_ref: String,
    pub purpose: String,
    pub plaintext_ref: Option<String>,
    pub commitment_ref: String,
    pub expected_commitment_ref: String,
    pub reveal_receipt_ref: Option<String>,
    pub has_reveal_authority: bool,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_handle_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecryptReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub encrypted_ref: String,
    pub requester_ref: String,
    pub purpose: String,
    pub plaintext_ref: Option<String>,
    pub commitment_ref: String,
    pub reveal_receipt_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

fn validate_input(input: &DecryptReceiptInput) -> Result<()> {
    validate_ref(&input.encrypted_ref, molten_preserves_core::view::FieldLabel("decrypt encrypted ref"))?;
    validate_ref(&input.requester_ref, molten_preserves_core::view::FieldLabel("decrypt requester ref"))?;
    Vocabulary::Purpose.validate(&input.purpose)?;
    validate_optional_ref(input.plaintext_ref.as_deref(), "decrypt plaintext ref")?;
    validate_ref(&input.commitment_ref, molten_preserves_core::view::FieldLabel("decrypt commitment ref"))?;
    validate_ref(
        &input.expected_commitment_ref,
        molten_preserves_core::view::FieldLabel("decrypt expected commitment ref"),
    )?;
    validate_optional_ref(input.reveal_receipt_ref.as_deref(), "decrypt reveal receipt ref")?;
    validate_refs(&input.authority_refs, "decrypt authority ref")?;
    validate_refs(&input.policy_refs, "decrypt policy ref")?;
    validate_refs(&input.resource_refs, "decrypt resource ref")?;
    validate_refs(&input.effect_handle_refs, "decrypt effect handle ref")
}

fn decrypt_diagnostics(input: &DecryptReceiptInput) -> Result<Vec<String>> {
    let evidence = GateEvidence {
        authority_refs: &input.authority_refs,
        policy_refs: &input.policy_refs,
        resource_refs: &input.resource_refs,
        effect_handle_refs: &input.effect_handle_refs,
        revocation_refs: &[],
        operation: "decrypt",
    };
    let mut diagnostics = gate_diagnostics(evidence)?;
    if !input.has_reveal_authority || input.reveal_receipt_ref.is_none() {
        diagnostics
            .push("decrypt requires a passing reveal receipt; encrypted refs alone are not authority".to_string());
    }
    if input.commitment_ref != input.expected_commitment_ref {
        diagnostics.push("decrypt commitment does not match encrypted ref commitment".to_string());
    }
    bounded_diagnostics(diagnostics, "decrypt diagnostics")
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn decrypt_receipt_value(input: &DecryptReceiptInput) -> Result<PackedValue> {
    validate_input(input)?;
    let diagnostics = decrypt_diagnostics(input)?;
    let decision = decision_of(&diagnostics);
    let plaintext_ref = input.plaintext_ref.as_deref().filter(|_| decision == "pass");
    let checks = if decision == "pass" { PASS_CHECKS } else { DENY_CHECKS };
    Ok(record("decrypt-receipt-v1", vec![
        string(SECRET_DECRYPT_RECEIPT_SCHEMA),
        record("decision", vec![string(decision)]),
        record("encrypted-ref", vec![string(&input.encrypted_ref)]),
        record("requester", vec![string(&input.requester_ref)]),
        record("purpose", vec![string(&input.purpose)]),
        record("plaintext-ref", vec![optional_ref_value(plaintext_ref)]),
        record("commitment", vec![string(&input.commitment_ref)]),
        record("reveal-receipt", vec![optional_ref_value(input.reveal_receipt_ref.as_deref())]),
        diagnostics_value(&diagnostics),
        checks_value(&checks.map(|name| (name, "pass"))),
    ]))
}

pub fn parse_decrypt_receipt(value: &PackedValue) -> Result<DecryptReceipt> {
    let fields = fields_of(value, "decrypt-receipt-v1", 10)?;
    require_schema(
        &fields[0],
        SECRET_DECRYPT_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("decrypt receipt"),
    )?;
    let decision = read_decision(&fields[1])?;
    let encrypted_ref =
        read_ref(&fields[2], "encrypted-ref", molten_preserves_core::view::FieldLabel("decrypt encrypted ref"))?;
    let requester_ref =
        read_ref(&fields[3], "requester", molten_preserves_core::view::FieldLabel("decrypt requester ref"))?;
    let purpose = read_string(&fields[4], "purpose", molten_preserves_core::view::FieldLabel("decrypt purpose"))?;
    Vocabulary::Purpose.validate(&purpose)?;
    let plaintext_ref = read_optional_ref(
        &fields[5],
        "plaintext-ref",
        molten_preserves_core::view::FieldLabel("decrypt plaintext ref"),
    )?;
    let commitment_ref =
        read_ref(&fields[6], "commitment", molten_preserves_core::view::FieldLabel("decrypt commitment"))?;
    let reveal_receipt_ref = read_optional_ref(
        &fields[7],
        "reveal-receipt",
        molten_preserves_core::view::FieldLabel("decrypt reveal receipt ref"),
    )?;
    let diagnostics = read_diagnostics(&fields[8])?;
    require_checks(&fields[9], if decision == "pass" { &PASS_CHECKS } else { &DENY_CHECKS })?;
    debug_assert_eq!(fields.len(), 10);
    debug_assert!(!decision.is_empty());
    Ok(DecryptReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        encrypted_ref,
        requester_ref,
        purpose,
        plaintext_ref,
        commitment_ref,
        reveal_receipt_ref,
        diagnostics,
        value: value.clone(),
    })
}
