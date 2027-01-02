//! UCAN verification receipts: building, and parsing with the shell rail's denials.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::view::*;

use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::wire::*;

const MAX_UCAN_RECEIPT_REFS: u64 = 1024;
const UCAN_VERIFICATION_RECEIPT_ARITY: u64 = 19;

// r[impl molten.authority.no_std_capability_authority_kernel]
pub fn ucan_verification_receipt(input: &UcanVerificationInput) -> Result<UcanVerificationReceipt> {
    validate_ucan_verification_input(input)?;
    let diagnostics = ucan_verification_diagnostics(input);
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let value = ucan_verification_receipt_value(input, decision, &diagnostics);
    let receipt_ref = canonical_hash(&value);
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(UcanVerificationReceipt {
        decision: String::from(decision),
        diagnostics,
        compact_token_ref: input.compact_token_ref.clone(),
        proofset_ref: input.proofset_ref.clone(),
        proof_refs: input.proof_refs.clone(),
        verification_key_refs: input.verification_key_refs.clone(),
        caveat_decision_refs: input.caveat_decision_refs.clone(),
        revocation_fact_refs: input.revocation_fact_refs.clone(),
        replay_fact_refs: input.replay_fact_refs.clone(),
        derived_grant_refs: input.derived_grant_refs.clone(),
        request_ref: input.request_ref.clone(),
        holder_ref: input.holder_ref.clone(),
        session_ref: input.session_ref.clone(),
        context_ref: input.context_ref.clone(),
        resource_ref: input.resource_ref.clone(),
        ability: input.ability.clone(),
        scope: input.scope.clone(),
        receipt_ref,
        value,
    })
}

pub fn parse_ucan_verification_receipt_value(value: &PackedValue) -> Result<UcanVerificationReceipt> {
    let receipt = simple_record_fields(value, "ucan-verification-receipt-v1", UCAN_VERIFICATION_RECEIPT_ARITY)?;
    require_supported_schema(
        &receipt[0],
        UCAN_VERIFICATION_RECEIPT_SCHEMA,
        crate::wire::FieldLabel("UCAN verification schema"),
    )?;
    let decision = labelled_string(&receipt[1], "decision")?;
    if !matches!(decision.as_str(), DECISION_PASS | DECISION_DENY) {
        return Err(KernelError::Unsupported {
            vocabulary: Vocabulary::UcanVerificationDecision,
            value: decision,
        });
    }
    debug_assert_eq!(receipt.len() as u64, UCAN_VERIFICATION_RECEIPT_ARITY);
    debug_assert!(!decision.is_empty());
    Ok(UcanVerificationReceipt {
        diagnostics: labelled_strings(&receipt[2], "diagnostics")?,
        compact_token_ref: labelled_ref(&receipt[3], "compact-token-ref")?,
        proofset_ref: labelled_ref(&receipt[4], "proofset-ref")?,
        proof_refs: labelled_refs(&receipt[5], "proof-refs")?,
        verification_key_refs: labelled_refs(&receipt[6], "verification-key-refs")?,
        caveat_decision_refs: labelled_refs(&receipt[7], "caveat-decision-refs")?,
        revocation_fact_refs: labelled_refs(&receipt[8], "revocation-fact-refs")?,
        replay_fact_refs: labelled_refs(&receipt[9], "replay-fact-refs")?,
        derived_grant_refs: labelled_refs(&receipt[10], "derived-grant-refs")?,
        request_ref: labelled_ref(&receipt[11], "request-ref")?,
        holder_ref: labelled_ref(&receipt[12], "holder-ref")?,
        session_ref: labelled_ref(&receipt[13], "session-ref")?,
        context_ref: labelled_ref(&receipt[14], "context-ref")?,
        resource_ref: labelled_ref(&receipt[15], "resource-ref")?,
        ability: labelled_string(&receipt[16], "ability")?,
        scope: labelled_string(&receipt[17], "scope")?,
        receipt_ref: validate_checks(&receipt[18], &decision).map(|()| canonical_hash(value))?,
        decision,
        value: value.clone(),
    })
}

fn ucan_verification_receipt_value(
    input: &UcanVerificationInput,
    decision: &str,
    diagnostics: &[String],
) -> PackedValue {
    record("ucan-verification-receipt-v1", vec![
        string(UCAN_VERIFICATION_RECEIPT_SCHEMA),
        text_field(crate::wire::RecordTag("decision"), decision),
        strings_field("diagnostics", diagnostics),
        text_field(crate::wire::RecordTag("compact-token-ref"), &input.compact_token_ref),
        text_field(crate::wire::RecordTag("proofset-ref"), &input.proofset_ref),
        strings_field("proof-refs", &input.proof_refs),
        strings_field("verification-key-refs", &input.verification_key_refs),
        strings_field("caveat-decision-refs", &input.caveat_decision_refs),
        strings_field("revocation-fact-refs", &input.revocation_fact_refs),
        strings_field("replay-fact-refs", &input.replay_fact_refs),
        strings_field("derived-grant-refs", &input.derived_grant_refs),
        text_field(crate::wire::RecordTag("request-ref"), &input.request_ref),
        text_field(crate::wire::RecordTag("holder-ref"), &input.holder_ref),
        text_field(crate::wire::RecordTag("session-ref"), &input.session_ref),
        text_field(crate::wire::RecordTag("context-ref"), &input.context_ref),
        text_field(crate::wire::RecordTag("resource-ref"), &input.resource_ref),
        text_field(crate::wire::RecordTag("ability"), &input.ability),
        text_field(crate::wire::RecordTag("scope"), &input.scope),
        ucan_checks_value(input, decision),
    ])
}

/// Every UCAN check's status in table order, then `<check "decision-bound" decision>`.
fn ucan_checks_value(input: &UcanVerificationInput, decision: &str) -> PackedValue {
    let statuses = UCAN_CHECKS.iter().map(|(name, predicate)| {
        let status = if predicate(&input.checks) {
            CHECK_STATUS_PASS
        } else {
            CHECK_STATUS_FAIL
        };
        (*name, status)
    });
    let checks = statuses.chain(core::iter::once(("decision-bound", decision))).collect::<Vec<_>>();
    checks_value(&checks)
}

/// A passing receipt may carry no failing check, and every receipt must bind its decision.
fn validate_checks(value: &PackedValue, decision: &str) -> Result<()> {
    let checks = simple_record_fields(value, "checks", 1)?;
    let entries = required_sequence_field(&checks[0], "UCAN verification check sequence")?;
    let mut is_decision_bound = false;
    for entry in entries {
        let check = simple_record_fields(entry, "check", 2)?;
        let name = required_string_field(&check[0], "UCAN verification check name")?;
        let status = required_string_field(&check[1], "UCAN verification check status")?;
        if name == "decision-bound" {
            is_decision_bound = status == decision;
            continue;
        }
        if decision == DECISION_PASS && status != CHECK_STATUS_PASS {
            return Err(RecordError::PassingReceiptFailingCheck { name }.into());
        }
    }
    if !is_decision_bound {
        return Err(KernelError::Denied("UCAN verification receipt missing decision-bound check"));
    }
    debug_assert!(is_decision_bound);
    debug_assert!(!entries.is_empty());
    Ok(())
}

fn labelled_string(value: &PackedValue, label: &str) -> Result<String> {
    Ok(record_string_field(value, RecordField {
        record: label,
        field: label,
    })?)
}

fn labelled_ref(value: &PackedValue, label: &str) -> Result<String> {
    Ok(record_content_ref_string(value, RecordField {
        record: label,
        field: label,
    })?)
}

fn labelled_refs(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    Ok(record_content_ref_strings(
        value,
        RecordField {
            record: label,
            field: label,
        },
        MAX_UCAN_RECEIPT_REFS,
    )?)
}

fn labelled_strings(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let record = simple_record_fields(value, label, 1)?;
    let entries = required_sequence_field(&record[0], label)?;
    entries.iter().map(|entry| Ok(required_string_field(entry, label)?)).collect()
}
