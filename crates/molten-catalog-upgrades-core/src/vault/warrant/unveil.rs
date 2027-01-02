//! Reveal receipts: an authority-, policy-, resource-, and effect-handle-bound decision to
//! disclose a secret's plaintext reference. A denied reveal never carries a plaintext reference.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::rules::*;

const LABEL: &str = "reveal-receipt-v1";
const PASS_CHECKS: [&str; 4] = [
    "authorized-reveal",
    "policy-bound",
    "resource-bound",
    "effect-handle-bound",
];
const DENY_CHECKS: [&str; 4] = [
    "deny-without-authority",
    "no-plaintext-on-deny",
    "ciphertext-not-authority",
    "audit-receipt",
];
const ENCRYPTED_CHECK: &str = "encrypted-ref-bound";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevealReceiptInput {
    pub secret_ref: String,
    pub encrypted_ref: Option<String>,
    pub requester_ref: String,
    pub purpose: String,
    pub plaintext_ref: Option<String>,
    pub commitment_ref: String,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_handle_refs: Vec<String>,
    pub revocation_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevealReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub secret_ref: String,
    pub encrypted_ref: Option<String>,
    pub requester_ref: String,
    pub purpose: String,
    pub plaintext_ref: Option<String>,
    pub commitment_ref: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

fn validate_input(input: &RevealReceiptInput) -> Result<()> {
    validate_ref(&input.secret_ref, molten_preserves_core::view::FieldLabel("reveal secret ref"))?;
    validate_optional_ref(input.encrypted_ref.as_deref(), "reveal encrypted ref")?;
    validate_ref(&input.requester_ref, molten_preserves_core::view::FieldLabel("reveal requester ref"))?;
    Vocabulary::Purpose.validate(&input.purpose)?;
    validate_optional_ref(input.plaintext_ref.as_deref(), "reveal plaintext ref")?;
    validate_ref(&input.commitment_ref, molten_preserves_core::view::FieldLabel("reveal commitment ref"))?;
    validate_refs(&input.authority_refs, "reveal authority ref")?;
    validate_refs(&input.policy_refs, "reveal policy ref")?;
    validate_refs(&input.resource_refs, "reveal resource ref")?;
    validate_refs(&input.effect_handle_refs, "reveal effect handle ref")?;
    validate_refs(&input.revocation_refs, "reveal revocation ref")
}

fn reveal_checks(decision: &str, has_encrypted_ref: bool) -> Vec<(&'static str, &'static str)> {
    let names = if decision == "pass" { PASS_CHECKS } else { DENY_CHECKS };
    let encrypted = has_encrypted_ref.then_some(ENCRYPTED_CHECK);
    names.into_iter().chain(encrypted).map(|name| (name, "pass")).collect()
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn reveal_receipt_value(input: &RevealReceiptInput) -> Result<PackedValue> {
    validate_input(input)?;
    let evidence = GateEvidence {
        authority_refs: &input.authority_refs,
        policy_refs: &input.policy_refs,
        resource_refs: &input.resource_refs,
        effect_handle_refs: &input.effect_handle_refs,
        revocation_refs: &input.revocation_refs,
        operation: "reveal",
    };
    let diagnostics = gate_diagnostics(evidence)?;
    let decision = decision_of(&diagnostics);
    let plaintext_ref = input.plaintext_ref.as_deref().filter(|_| decision == "pass");
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(decision == "pass" || plaintext_ref.is_none());
    Ok(record(LABEL, vec![
        string(SECRET_REVEAL_RECEIPT_SCHEMA),
        record("decision", vec![string(decision)]),
        record("secret", vec![string(&input.secret_ref)]),
        record("encrypted-ref", vec![optional_ref_value(input.encrypted_ref.as_deref())]),
        record("requester", vec![string(&input.requester_ref)]),
        record("purpose", vec![string(&input.purpose)]),
        record("plaintext-ref", vec![optional_ref_value(plaintext_ref)]),
        record("commitment", vec![string(&input.commitment_ref)]),
        diagnostics_value(&diagnostics),
        checks_value(&reveal_checks(decision, input.encrypted_ref.is_some())),
    ]))
}

/// Accepts the current ten-field receipt and the nine-field form that predates `encrypted-ref`.
pub fn parse_reveal_receipt(value: &PackedValue) -> Result<RevealReceipt> {
    let fields = fields_of(value, LABEL, 10).or_else(|_| fields_of(value, LABEL, 9))?;
    require_schema(
        &fields[0],
        SECRET_REVEAL_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("reveal receipt"),
    )?;
    let decision = read_decision(&fields[1])?;
    let secret_ref = read_ref(&fields[2], "secret", molten_preserves_core::view::FieldLabel("reveal secret ref"))?;
    let (encrypted_ref, rest) = if fields.len() == 10 {
        (
            read_optional_ref(
                &fields[3],
                "encrypted-ref",
                molten_preserves_core::view::FieldLabel("reveal encrypted ref"),
            )?,
            &fields[4..],
        )
    } else {
        (None, &fields[3..])
    };
    let [requester, purpose, plaintext, commitment, diagnostics, checks] = rest else {
        return Err(KernelError::invalid_harness("expected <reveal-receipt-v1 ...> with arity 9"));
    };
    let requester_ref =
        read_ref(requester, "requester", molten_preserves_core::view::FieldLabel("reveal requester ref"))?;
    let purpose = read_string(purpose, "purpose", molten_preserves_core::view::FieldLabel("reveal purpose"))?;
    let plaintext_ref =
        read_optional_ref(plaintext, "plaintext-ref", molten_preserves_core::view::FieldLabel("reveal plaintext ref"))?;
    let commitment_ref =
        read_ref(commitment, "commitment", molten_preserves_core::view::FieldLabel("reveal commitment"))?;
    let diagnostics = read_diagnostics(diagnostics)?;
    Vocabulary::Purpose.validate(&purpose)?;
    require_checks(checks, if decision == "pass" { &PASS_CHECKS } else { &DENY_CHECKS })?;
    if encrypted_ref.is_some() {
        require_checks(checks, &[ENCRYPTED_CHECK])?;
    }
    debug_assert!(fields.len() == 9 || fields.len() == 10);
    debug_assert!(!decision.is_empty());
    Ok(RevealReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        secret_ref,
        encrypted_ref,
        requester_ref,
        purpose,
        plaintext_ref,
        commitment_ref,
        diagnostics,
        value: value.clone(),
    })
}
