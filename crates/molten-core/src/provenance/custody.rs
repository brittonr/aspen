//! Archive receipt expectations checked against their observations and evidence digests.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_archive_receipts(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let observations: alloc::collections::BTreeMap<&str, &ArchiveReceiptObservation> = input
        .archive_observations
        .iter()
        .map(|observation| (observation.id.as_str(), observation))
        .collect();
    for receipt in &input.archive_receipts {
        validate_archive_expectation(receipt, diagnostics);
        let Some(observation) = observations.get(receipt.id.as_str()) else {
            report_missing_archive_observation(receipt, diagnostics);
            continue;
        };
        validate_observed_archive(receipt, observation, diagnostics);
    }
}

fn report_missing_archive_observation(
    receipt: &ArchiveReceiptExpectation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    push_diagnostic_with_support(
        diagnostics,
        DiagnosticCode::MissingArchiveReceipt,
        &receipt.id,
        "archive receipt observation is missing",
        vec![
            format!("expectation:archive:{}:status={}", receipt.id, receipt.status),
            format!("observation:archive:{}=missing", receipt.id),
        ],
    );
}

fn validate_observed_archive(
    receipt: &ArchiveReceiptExpectation,
    observation: &ArchiveReceiptObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    compare_required(
        FieldComparison {
            code: DiagnosticCode::InvalidArchiveReceipt,
            subject: &receipt.id,
            field: "archive source revision",
            expected: &receipt.source_revision,
            observed: observation.nix_revision.as_deref(),
        },
        diagnostics,
    );
    validate_archive_presence(receipt, observation, diagnostics);
    validate_evidence_files(receipt, observation, diagnostics);
}

fn validate_archive_presence(
    receipt: &ArchiveReceiptExpectation,
    observation: &ArchiveReceiptObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    if !observation.archive_present {
        push_diagnostic_with_support(
            diagnostics,
            DiagnosticCode::MissingArchiveReceipt,
            &receipt.id,
            format!("archive path is missing: {}", receipt.archive_path),
            vec![
                format!("expectation:archive:{}:path={}", receipt.id, receipt.archive_path),
                format!("observation:archive:{}:archive_present=false", receipt.id),
            ],
        );
    }
}

fn validate_archive_expectation(
    receipt: &ArchiveReceiptExpectation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    validate_archive_identity(receipt, diagnostics);
    if !contains_boundary_non_claims(&receipt.non_claims) {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidArchiveReceipt,
            &receipt.id,
            "archive receipt must retain upstream/downstream correctness and release non-claims",
        );
    }
    validate_archive_evidence_bindings(receipt, diagnostics);
}

fn validate_archive_identity(
    receipt: &ArchiveReceiptExpectation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let has_missing_identity = receipt.id.trim().is_empty()
        || receipt.source_coordinate.trim().is_empty()
        || receipt.nix_input.trim().is_empty();
    let has_invalid_binding = !is_safe_relative_path(&receipt.archive_path)
        || receipt.evidence_files.is_empty()
        || !is_exact_revision(&receipt.source_revision);
    if has_missing_identity || has_invalid_binding || receipt.status != REQUIRED_ARCHIVE_STATUS {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidArchiveReceipt,
            &receipt.id,
            "archive receipt must bind a source, exact revision, archived status, path, and evidence files",
        );
    }
}

fn validate_archive_evidence_bindings(
    receipt: &ArchiveReceiptExpectation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    for evidence in &receipt.evidence_files {
        if !is_safe_relative_path(&evidence.relative_path)
            || !is_lowercase_hex_bytes(evidence.blake3.as_bytes(), BLAKE3_HEX_LENGTH)
        {
            push_diagnostic(
                diagnostics,
                DiagnosticCode::InvalidArchiveReceipt,
                &receipt.id,
                format!("invalid archive evidence binding: {}", evidence.relative_path),
            );
        }
    }
}

fn contains_boundary_non_claims(non_claims: &[String]) -> bool {
    let joined = non_claims.join(" ").to_ascii_lowercase();
    joined.contains("does not prove upstream correctness")
        && joined.contains("does not prove downstream integration correctness")
        && joined.contains("release eligibility")
}

fn validate_evidence_files(
    receipt: &ArchiveReceiptExpectation,
    observation: &ArchiveReceiptObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let observed: alloc::collections::BTreeMap<&str, Option<&str>> = observation
        .evidence_files
        .iter()
        .map(|file| (file.relative_path.as_str(), file.blake3.as_deref()))
        .collect();
    for expected in &receipt.evidence_files {
        compare_required(
            FieldComparison {
                code: DiagnosticCode::InvalidArchiveReceipt,
                subject: &receipt.id,
                field: &format!("evidence digest for {}", expected.relative_path),
                expected: &expected.blake3,
                observed: observed.get(expected.relative_path.as_str()).copied().flatten(),
            },
            diagnostics,
        );
    }
}
