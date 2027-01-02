//! Basalt contract authority: bare UCAN refs never authorize; verified grants bound to UCAN
//! verification receipts produce an evidence-only authority receipt.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::records::*;
use crate::fault::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const BASALT_UCAN_AUTHORITY_RECEIPT_SCHEMA: &str = "molten.runtime.basalt-ucan-authority-receipt.v1";
const DECISION_PASS: &str = "pass";
const DECISION_DENY: &str = "deny";
const BASALT_AUTHORITY_COMPONENT: &str = "basalt-contract";
const MAX_SPINE_DIAGNOSTICS: usize = 256;

type BoundaryResult<T> = core::result::Result<T, RuntimeBoundaryError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasaltUcanAuthorityReceipt {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub derived_grant_refs: Vec<String>,
    pub value: PackedValue,
    pub receipt_ref: String,
}

/// Expected resource and ability checked against a [`BasaltRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BasaltTarget<'a> {
    pub resource: &'a str,
    pub ability: &'a str,
}

/// An invalid-input boundary error for a ref the shell would have rejected, with the shell's
/// rendering of that rejection.
pub(crate) fn invalid_ref(
    component: molten_preserves_core::view::FieldLabel<'static>,
    reference: &str,
) -> BoundaryResult<()> {
    crate::denial::validate_content_ref(reference)
        .map_err(|error| RuntimeBoundaryError::invalid_input(component.as_str(), error.shell_display()))
}

pub fn evaluate_basalt_request(request: &BasaltRequest, expected: BasaltTarget<'_>) -> BoundaryResult<()> {
    invalid_ref(molten_preserves_core::view::FieldLabel(BASALT_AUTHORITY_COMPONENT), &request.ucan_ref)?;
    if request.resource != expected.resource || request.ability != expected.ability {
        return Err(RuntimeBoundaryError::denied_operation(
            BASALT_AUTHORITY_COMPONENT,
            format!("request does not match resource={} ability={}", expected.resource, expected.ability),
        ));
    }
    Err(RuntimeBoundaryError::denied_operation(
        BASALT_AUTHORITY_COMPONENT,
        "bare ucan_ref is not current authority; verified grant refs and UCAN verification receipt refs are required",
    ))
}

pub fn evaluate_basalt_ucan_authority(input: &BasaltUcanAuthorityInput) -> BoundaryResult<BasaltUcanAuthorityReceipt> {
    validate_basalt_ucan_input(input)?;
    let diagnostics = basalt_ucan_diagnostics(input)?;
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let derived_grant_refs = input.verified_grants.iter().map(|grant| grant.grant_ref.clone()).collect::<Vec<_>>();
    let value = basalt_ucan_receipt_value(input, decision, &diagnostics, &derived_grant_refs);
    Ok(BasaltUcanAuthorityReceipt {
        decision: decision.to_string(),
        diagnostics,
        derived_grant_refs,
        receipt_ref: canonical_hash(&value),
        value,
    })
}

fn validate_basalt_ucan_input(input: &BasaltUcanAuthorityInput) -> BoundaryResult<()> {
    let refs = [
        &input.holder_ref,
        &input.session_ref,
        &input.context_ref,
        &input.request_ref,
        &input.basalt_policy_ref,
        &input.basalt_policy_source_ref,
        &input.basalt_policy_export_ref,
        &input.proofset_ref,
    ];
    let receipts = input.ucan_verification_receipt_refs.iter();
    let component = molten_preserves_core::view::FieldLabel(BASALT_AUTHORITY_COMPONENT);
    for reference in refs.into_iter().chain(receipts) {
        invalid_ref(component, reference)?;
    }
    for grant in &input.verified_grants {
        let grant_refs = [
            &grant.grant_ref,
            &grant.verification_receipt_ref,
            &grant.holder_ref,
            &grant.session_ref,
            &grant.context_ref,
        ];
        for reference in grant_refs {
            invalid_ref(component, reference)?;
        }
    }
    debug_assert_eq!(refs.len(), 8);
    debug_assert!(!input.holder_ref.is_empty());
    Ok(())
}

fn append_diagnostic(mut diagnostics: Vec<String>, diagnostic: String) -> BoundaryResult<Vec<String>> {
    let next = diagnostics
        .len()
        .checked_add(1)
        .ok_or_else(|| RuntimeBoundaryError::invalid_input(BASALT_AUTHORITY_COMPONENT, "diagnostic count overflow"))?;
    if next > MAX_SPINE_DIAGNOSTICS {
        return Err(RuntimeBoundaryError::invalid_input(BASALT_AUTHORITY_COMPONENT, "diagnostics exceeded bound"));
    }
    diagnostics.push(diagnostic);
    Ok(diagnostics)
}

struct FieldMismatch<'a> {
    label: &'a str,
    actual: &'a str,
    expected: &'a str,
}

fn mismatch_diagnostic(check: FieldMismatch<'_>) -> Option<String> {
    (check.actual != check.expected)
        .then(|| format!("verified grant {} mismatch expected {} actual {}", check.label, check.expected, check.actual))
}

fn basalt_ucan_diagnostics(input: &BasaltUcanAuthorityInput) -> BoundaryResult<Vec<String>> {
    let mut diagnostics = Vec::new();
    if input.ucan_verification_receipt_refs.is_empty() {
        diagnostics = append_diagnostic(diagnostics, "missing UCAN verification receipt refs".to_string())?;
    }
    if input.verified_grants.is_empty() {
        diagnostics = append_diagnostic(diagnostics, "missing verified UCAN-derived grants".to_string())?;
    }
    if !input.policy_allows {
        diagnostics = append_diagnostic(diagnostics, "Basalt policy denied requested resource or ability".to_string())?;
    }
    for grant in &input.verified_grants {
        if !input.ucan_verification_receipt_refs.contains(&grant.verification_receipt_ref) {
            diagnostics = append_diagnostic(
                diagnostics,
                format!("grant {} is not bound to a supplied UCAN verification receipt", grant.grant_ref),
            )?;
        }
        for note in [
            mismatch_diagnostic(FieldMismatch {
                label: "holder",
                actual: &grant.holder_ref,
                expected: &input.holder_ref,
            }),
            mismatch_diagnostic(FieldMismatch {
                label: "session",
                actual: &grant.session_ref,
                expected: &input.session_ref,
            }),
            mismatch_diagnostic(FieldMismatch {
                label: "context",
                actual: &grant.context_ref,
                expected: &input.context_ref,
            }),
            mismatch_diagnostic(FieldMismatch {
                label: "resource",
                actual: &grant.resource,
                expected: &input.resource,
            }),
            mismatch_diagnostic(FieldMismatch {
                label: "ability",
                actual: &grant.ability,
                expected: &input.ability,
            }),
        ]
        .into_iter()
        .flatten()
        {
            diagnostics = append_diagnostic(diagnostics, note)?;
        }
    }
    debug_assert!(diagnostics.len() <= MAX_SPINE_DIAGNOSTICS);
    debug_assert!(input.policy_allows || !diagnostics.is_empty());
    Ok(diagnostics)
}

fn labelled(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> PackedValue {
    record(label.as_str(), vec![string(value)])
}

fn basalt_ucan_receipt_value(
    input: &BasaltUcanAuthorityInput,
    decision: &str,
    diagnostics: &[String],
    derived_grant_refs: &[String],
) -> PackedValue {
    let enforcement = if input.policy_allows {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    debug_assert!(matches!(decision, DECISION_PASS | DECISION_DENY));
    debug_assert!(matches!(enforcement, DECISION_PASS | DECISION_DENY));
    let field = molten_preserves_core::view::FieldLabel;
    record("basalt-ucan-authority-receipt-v1", vec![
        string(BASALT_UCAN_AUTHORITY_RECEIPT_SCHEMA),
        labelled(field("decision"), decision),
        labelled(field("contract-id"), &input.contract_id),
        labelled(field("resource"), &input.resource),
        labelled(field("ability"), &input.ability),
        labelled(field("holder-ref"), &input.holder_ref),
        labelled(field("session-ref"), &input.session_ref),
        labelled(field("context-ref"), &input.context_ref),
        labelled(field("request-ref"), &input.request_ref),
        labelled(field("basalt-policy-ref"), &input.basalt_policy_ref),
        labelled(field("basalt-policy-source-ref"), &input.basalt_policy_source_ref),
        labelled(field("basalt-policy-export-ref"), &input.basalt_policy_export_ref),
        labelled(field("ucan-proofset-ref"), &input.proofset_ref),
        record("ucan-verification-receipt-refs", vec![refs_sequence(&input.ucan_verification_receipt_refs)]),
        record("derived-grant-refs", vec![refs_sequence(derived_grant_refs)]),
        record("diagnostics", vec![refs_sequence(diagnostics)]),
        labelled(field("basalt-enforcement-result"), enforcement),
        labelled(field("evidence-only"), "authority-receipt-does-not-grant-future-authority"),
    ])
}
