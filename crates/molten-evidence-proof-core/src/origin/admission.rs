//! Build verification and per-operation trust admission.

use super::codec::encode::*;
use super::rules::*;
use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

struct BuildChecks {
    receipts: Vec<BuildVerificationReceipt>,
    refs: Vec<String>,
    diagnostics: Vec<String>,
}

struct RecordMatch {
    record: Option<Record>,
    diagnostics: Vec<String>,
}

/// Operation and evaluation profile pair used to select a minimum provenance trust threshold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationProfile<'a> {
    pub operation: &'a str,
    pub profile: &'a str,
}

/// Verifies that a build record names the artifact actually produced.
pub fn verify_build(input: &BuildVerificationInput<'_>) -> Result<BuildVerification> {
    validate_ref(input.actual_artifact_ref, molten_preserves_core::view::FieldLabel("provenance actual artifact ref"))?;
    let build_record = parse_build_record(input.build_record_value)?;
    let mut diagnostics = input.prior_diagnostics.to_vec();
    if build_record.expected_artifact_ref != input.actual_artifact_ref {
        diagnostics.push(format!(
            "build artifact mismatch: expected {}, got {}",
            build_record.expected_artifact_ref, input.actual_artifact_ref
        ));
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let receipt_value = build_verify_receipt_value(&BuildVerifyReceiptValueInput {
        decision,
        expected_artifact_ref: &build_record.expected_artifact_ref,
        actual_artifact_ref: input.actual_artifact_ref,
        build_record_ref: &build_record.record_ref,
        diagnostics: &diagnostics,
    });
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!build_record.record_ref.is_empty());
    Ok(BuildVerification {
        decision: decision.to_owned(),
        receipt_ref: molten_preserves_core::build::canonical_hash(&receipt_value),
        receipt_value,
        build_record_ref: build_record.record_ref,
        expected_artifact_ref: build_record.expected_artifact_ref,
        actual_artifact_ref: input.actual_artifact_ref.to_owned(),
        diagnostics,
    })
}

/// Admits or denies `input.operation` on an artifact from its provenance records and build
/// verification receipts.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn evaluate(input: &EvaluationInput<'_>) -> Result<Evaluation> {
    validate_ref(input.artifact_ref, molten_preserves_core::view::FieldLabel("provenance evaluation artifact ref"))?;
    validate_profile(input.profile)?;
    ensure_ref_bound(RefBound {
        len: input.provenance_values.len(),
        max: MAX_PROVENANCE_REFS,
        context: "provenance values",
    })?;
    ensure_ref_bound(RefBound {
        len: input.build_verification_values.len(),
        max: MAX_PROVENANCE_REFS,
        context: "provenance build verification values",
    })?;
    let mut diagnostics = input.prior_diagnostics.to_vec();
    let build_checks = parse_build_checks(input.build_verification_values);
    diagnostics.extend(build_checks.diagnostics);
    let record_match = find_matching_record(input.provenance_values, input.artifact_ref);
    diagnostics.extend(record_match.diagnostics);
    let matched = record_match.record;
    let matched_record_ref = matched.as_ref().map(|record| record.record_ref.clone());
    let threshold = operation_profile_threshold(OperationProfile {
        operation: input.operation,
        profile: input.profile,
    });
    let trust_state = matched.as_ref().map_or(TRUST_STATE_UNKNOWN, |record| record.trust_state.as_str());
    if matched.is_some() && !trust_state_satisfies_threshold(trust_state, &threshold) {
        diagnostics.push(threshold_diagnostic(
            ThresholdFailure {
                trust_state,
                artifact_ref: input.artifact_ref,
            },
            &threshold,
        ));
    }
    if let Some(record) = matched.as_ref().filter(|record| record.trust_state == TRUST_STATE_REPRODUCIBLE_VERIFIED) {
        let binding = evaluate_build_verification_binding(record, input.artifact_ref, &build_checks.receipts);
        diagnostics.extend(binding.diagnostics);
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let receipt_value = receipt_value(&ReceiptValueInput {
        decision,
        operation: input.operation,
        profile: input.profile,
        artifact_ref: input.artifact_ref,
        trust_state,
        record_ref: matched_record_ref.as_deref(),
        build_verification_refs: &build_checks.refs,
        diagnostics: &diagnostics,
    });
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(build_checks.receipts.len() <= input.build_verification_values.len());
    Ok(Evaluation {
        decision: decision.to_owned(),
        receipt_ref: molten_preserves_core::build::canonical_hash(&receipt_value),
        receipt_value,
        matched_record_ref,
        diagnostics,
    })
}

fn parse_build_checks(values: &[molten_preserves_core::model::PackedValue]) -> BuildChecks {
    let mut checks = BuildChecks {
        receipts: Vec::with_capacity(values.len()),
        refs: Vec::with_capacity(values.len()),
        diagnostics: Vec::new(),
    };
    for value in values {
        match parse_build_verification_receipt(value) {
            Ok(receipt) => {
                checks.refs.push(receipt.receipt_ref.clone());
                checks.receipts.push(receipt);
            }
            Err(error) => checks
                .diagnostics
                .push(format!("malformed provenance build verification receipt: {}", error.nested())),
        }
    }
    checks
}

/// The first record for `artifact_ref`, with diagnostics for malformed or missing records.
fn find_matching_record(values: &[molten_preserves_core::model::PackedValue], artifact_ref: &str) -> RecordMatch {
    let mut diagnostics = Vec::with_capacity(values.len());
    let mut has_mismatched_record = false;
    for value in values {
        match parse_record(value) {
            Ok(record) if record.artifact_ref == artifact_ref => {
                return RecordMatch {
                    record: Some(record),
                    diagnostics,
                };
            }
            Ok(_) => has_mismatched_record = true,
            Err(error) => diagnostics.push(format!("malformed provenance record: {}", error.nested())),
        }
    }
    if values.is_empty() {
        diagnostics.push(format!("missing provenance evidence for {artifact_ref}"));
    } else if has_mismatched_record {
        diagnostics.push(format!("no provenance record matches artifact {artifact_ref}"));
    }
    debug_assert!(!artifact_ref.is_empty());
    debug_assert!(diagnostics.len() <= values.len().saturating_add(1));
    RecordMatch {
        record: None,
        diagnostics,
    }
}

/// The minimum trust state `target.operation` needs under `target.profile`.
pub fn operation_profile_threshold<'a>(target: OperationProfile<'a>) -> ProvenanceProfileThreshold<'a> {
    let is_strong = operation_requires_strong_provenance(target.operation);
    let minimum_trust_state = if is_strong {
        TRUST_STATE_REPRODUCIBLE_VERIFIED
    } else if target.profile == PROFILE_LOCAL_TEST {
        TRUST_STATE_SANDBOX_ONLY
    } else {
        TRUST_STATE_REVIEWED
    };
    ProvenanceProfileThreshold {
        operation: target.operation,
        profile: target.profile,
        minimum_trust_state,
        reproducible_build_verification_required: is_strong,
    }
}

fn trust_state_satisfies_threshold(trust_state: &str, threshold: &ProvenanceProfileThreshold<'_>) -> bool {
    match threshold.minimum_trust_state {
        TRUST_STATE_SANDBOX_ONLY => matches!(
            trust_state,
            TRUST_STATE_SANDBOX_ONLY
                | TRUST_STATE_REVIEWED
                | TRUST_STATE_REPRODUCIBLE_VERIFIED
                | TRUST_STATE_POLICY_TRUSTED
        ),
        TRUST_STATE_REVIEWED => {
            matches!(trust_state, TRUST_STATE_REVIEWED | TRUST_STATE_REPRODUCIBLE_VERIFIED | TRUST_STATE_POLICY_TRUSTED)
        }
        TRUST_STATE_REPRODUCIBLE_VERIFIED => is_strong_trust_state(trust_state),
        _ => false,
    }
}

struct ThresholdFailure<'a> {
    trust_state: &'a str,
    artifact_ref: &'a str,
}

fn threshold_diagnostic(failure: ThresholdFailure<'_>, threshold: &ProvenanceProfileThreshold<'_>) -> String {
    if threshold.minimum_trust_state == TRUST_STATE_REPRODUCIBLE_VERIFIED && !is_strong_trust_state(failure.trust_state)
    {
        format!(
            "operation {} under profile {} requires stronger provenance than {} for artifact {}",
            threshold.operation, threshold.profile, failure.trust_state, failure.artifact_ref
        )
    } else {
        format!(
            "provenance trust state {} is below required {} for operation {} under profile {} for artifact {}",
            failure.trust_state,
            threshold.minimum_trust_state,
            threshold.operation,
            threshold.profile,
            failure.artifact_ref
        )
    }
}

fn operation_requires_strong_provenance(operation: &str) -> bool {
    matches!(
        operation,
        OPERATION_INSTALL_POLICY_ARTIFACT
            | OPERATION_INSTALL_MIGRATION_RECIPE
            | OPERATION_INSTALL_PRODUCTION_EXECUTABLE
            | OPERATION_REMOTE_SYNC_EXECUTE
    )
}

fn is_strong_trust_state(trust_state: &str) -> bool {
    matches!(trust_state, TRUST_STATE_REPRODUCIBLE_VERIFIED | TRUST_STATE_POLICY_TRUSTED)
}
