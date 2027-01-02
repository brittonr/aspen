//! Direct binding of reproducible provenance to a passing build verification, and the
//! evidence-only boundary of provenance receipts.

use super::model::*;
use super::rules::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The most diagnostics one build verification receipt contributes to an unbound candidate.
const MAX_RECEIPT_DIAGNOSTICS: usize = 3;

/// Binds a reproducible-verified record to the first passing receipt for `artifact_ref` whose
/// build record the provenance record names; otherwise reports why every candidate fails.
// r[impl molten.provenance_state_proof.direct_binding_ref_envelope]
pub fn evaluate_build_verification_binding<V, W>(
    record: &Record<V>,
    artifact_ref: &str,
    receipts: &[BuildVerificationReceipt<W>],
) -> BuildVerificationBinding {
    let unbound = |diagnostics: Vec<String>| BuildVerificationBinding {
        provenance_record_ref: record.record_ref.clone(),
        artifact_ref: artifact_ref.to_owned(),
        matched_receipt_ref: None,
        matched_build_record_ref: None,
        is_bound: false,
        diagnostics,
    };
    let bound = ensure_ref_bound(RefBound {
        len: receipts.len(),
        max: super::MAX_PROVENANCE_REFS,
        context: "provenance build verification receipts",
    })
    .and_then(|()| {
        ensure_ref_bound(RefBound {
            len: record.build_record_refs.len(),
            max: super::MAX_PROVENANCE_REFS,
            context: "provenance build record ref",
        })
    });
    if let Err(error) = bound {
        return unbound(vec![error.nested()]);
    }
    if receipts.is_empty() {
        return unbound(vec![format!(
            "reproducible-verified provenance for {artifact_ref} requires a passing build verification receipt"
        )]);
    }
    if record.build_record_refs.is_empty() {
        return unbound(vec![format!(
            "reproducible-verified provenance for {artifact_ref} must bind at least one build record ref"
        )]);
    }
    let mut candidate_diagnostics = Vec::with_capacity(receipts.len().saturating_mul(MAX_RECEIPT_DIAGNOSTICS));
    for receipt in receipts {
        let receipt_diagnostics = receipt_mismatches(record, artifact_ref, receipt);
        if receipt_diagnostics.is_empty() {
            return BuildVerificationBinding {
                provenance_record_ref: record.record_ref.clone(),
                artifact_ref: artifact_ref.to_owned(),
                matched_receipt_ref: Some(receipt.receipt_ref.clone()),
                matched_build_record_ref: Some(receipt.build_record_ref.clone()),
                is_bound: true,
                diagnostics: Vec::new(),
            };
        }
        candidate_diagnostics.extend(receipt_diagnostics);
    }
    debug_assert!(!receipts.is_empty());
    debug_assert!(!candidate_diagnostics.is_empty());
    unbound(candidate_diagnostics)
}

/// Why `receipt` cannot bind `record` for `artifact_ref`; empty when it binds.
fn receipt_mismatches<V, W>(
    record: &Record<V>,
    artifact_ref: &str,
    receipt: &BuildVerificationReceipt<W>,
) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(MAX_RECEIPT_DIAGNOSTICS);
    if receipt.decision != "pass" {
        diagnostics
            .push(format!("build verification receipt {} decision is {}", receipt.receipt_ref, receipt.decision));
    }
    if receipt.expected_artifact_ref != artifact_ref || receipt.actual_artifact_ref != artifact_ref {
        diagnostics.push(format!(
            "build verification receipt {} does not match artifact {}: expected {} actual {}",
            receipt.receipt_ref, artifact_ref, receipt.expected_artifact_ref, receipt.actual_artifact_ref
        ));
    }
    if !record.build_record_refs.iter().any(|reference| reference == &receipt.build_record_ref) {
        diagnostics.push(format!(
            "build verification receipt {} build record {} is not bound by provenance record {}",
            receipt.receipt_ref, receipt.build_record_ref, record.record_ref
        ));
    }
    debug_assert!(diagnostics.len() <= MAX_RECEIPT_DIAGNOSTICS);
    if receipt.decision != "pass" {
        debug_assert!(!diagnostics.is_empty());
    }
    diagnostics
}

/// Denies unless every non-provenance gate an operation needs is evidenced alongside its
/// provenance receipts: provenance alone grants no other trust.
pub fn evaluate_advisory_boundary(input: &AdvisoryBoundaryInput<'_>) -> Result<AdvisoryBoundaryDecision> {
    let gates = [
        (input.authority_refs, "authority"),
        (input.policy_refs, "policy"),
        (input.resource_refs, "resource"),
        (input.source_gate_refs, "source-gate"),
        (input.transport_refs, "transport"),
        (input.retention_refs, "retention"),
        (input.execution_refs, "execution"),
    ];
    validate_refs(input.provenance_receipt_refs, "provenance receipt ref")?;
    for (refs, gate) in gates {
        validate_refs(refs, &format!("{gate} ref"))?;
    }
    let mut diagnostics = Vec::with_capacity(gates.len().saturating_add(1));
    if input.provenance_receipt_refs.is_empty() {
        diagnostics.push(format!("provenance receipt evidence missing for operation {}", input.operation));
    }
    for (refs, gate) in gates {
        if refs.is_empty() {
            diagnostics.push(format!(
                "provenance receipts for operation {} remain evidence-only and do not grant {gate} trust",
                input.operation
            ));
        }
    }
    diagnostics.sort();
    diagnostics.dedup();
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" }.to_owned();
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(diagnostics.len() <= gates.len().saturating_add(1));
    Ok(AdvisoryBoundaryDecision { decision, diagnostics })
}
