//! Row bounds and reviewed Git source rows checked against manifest, lock, and Nix observations.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod pins;

pub(super) fn validate_bounds(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    validate_collection_bounds(input, diagnostics);
    validate_receipt_evidence_bounds(&input.archive_receipts, diagnostics);
}

fn validate_collection_bounds(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let exports = input.distribution.source_export_artifacts.len();
    for (subject, actual, maximum) in [
        ("dependency rows", input.dependencies.len(), MAX_DEPENDENCY_ROWS),
        ("dependency observations", input.observations.len(), MAX_DEPENDENCY_ROWS),
        ("registry dependency rows", input.registry_dependencies.len(), MAX_REGISTRY_ROWS),
        ("registry dependency observations", input.registry_observations.len(), MAX_REGISTRY_ROWS),
        ("resolved package identities", input.resolved_package_identities.len(), MAX_DEPENDENCY_ROWS),
        ("archive receipts", input.archive_receipts.len(), MAX_ARCHIVE_RECEIPTS),
        ("archive observations", input.archive_observations.len(), MAX_ARCHIVE_RECEIPTS),
        ("notice artifacts", input.distribution.notice_artifacts.len(), MAX_DISTRIBUTION_ARTIFACTS),
        ("source export artifacts", exports, MAX_DISTRIBUTION_ARTIFACTS),
    ] {
        check_bound(subject, crate::shared::UsizeBound { actual, maximum }, diagnostics);
    }
}

fn validate_receipt_evidence_bounds(
    receipts: &[ArchiveReceiptExpectation],
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    for receipt in receipts {
        check_bound(
            &format!("archive evidence files for {}", receipt.id),
            crate::shared::UsizeBound {
                actual: receipt.evidence_files.len(),
                maximum: MAX_EVIDENCE_FILES_PER_RECEIPT,
            },
            diagnostics,
        );
    }
}

fn check_bound(
    subject: &str,
    bound: crate::shared::UsizeBound,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    if bound.actual <= bound.maximum {
        return;
    }
    push_diagnostic(
        diagnostics,
        DiagnosticCode::BoundExceeded,
        subject,
        format!("observed {} entries; maximum is {}", bound.actual, bound.maximum),
    );
}

pub(super) fn validate_dependency_rows(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let observations = observation_index(&input.observations, diagnostics);
    debug_assert!(observations.len() <= input.observations.len());
    let mut manifest_dependencies = alloc::collections::BTreeSet::new();
    let mut package_identities =
        alloc::collections::BTreeMap::<(String, String), alloc::collections::BTreeSet<(String, String)>>::new();

    for expectation in &input.dependencies {
        pins::validate_expectation(expectation, diagnostics);
        if !manifest_dependencies.insert(expectation.manifest_dependency.clone()) {
            push_diagnostic(
                diagnostics,
                DiagnosticCode::DuplicateDependency,
                &expectation.manifest_dependency,
                "manifest dependency appears more than once in the release profile",
            );
        }
        package_identities
            .entry((expectation.package_name.clone(), expectation.package_version.clone()))
            .or_default()
            .insert((expectation.source_coordinate.clone(), expectation.immutable_revision.clone()));

        let Some(observation) = observations.get(expectation.manifest_dependency.as_str()) else {
            push_diagnostic(
                diagnostics,
                DiagnosticCode::MissingSourceRow,
                &expectation.manifest_dependency,
                "manifest, lock, and Nix observations are missing",
            );
            continue;
        };
        pins::validate_manifest_and_lock(expectation, observation, diagnostics);
        pins::validate_nix_and_package(expectation, observation, diagnostics);
    }
    debug_assert!(manifest_dependencies.len() <= input.dependencies.len());

    for ((package_name, package_version), sources) in package_identities {
        if sources.len() <= 1 {
            continue;
        }
        push_diagnostic(
            diagnostics,
            DiagnosticCode::DuplicatePackageIdentity,
            format!("{package_name}@{package_version}"),
            format!("canonical package identity resolves from distinct sources: {sources:?}"),
        );
    }
}

fn observation_index<'a>(
    observations: &'a [DependencyObservation],
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) -> alloc::collections::BTreeMap<&'a str, &'a DependencyObservation> {
    let mut index = alloc::collections::BTreeMap::new();
    for observation in observations {
        if index.insert(observation.manifest_dependency.as_str(), observation).is_some() {
            push_diagnostic(
                diagnostics,
                DiagnosticCode::DuplicateDependency,
                &observation.manifest_dependency,
                "dependency observation appears more than once",
            );
        }
    }
    index
}
