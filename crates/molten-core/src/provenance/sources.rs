//! Row bounds and reviewed Git source rows checked against manifest, lock, and Nix observations.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_bounds(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    check_bound("dependency rows", input.dependencies.len(), MAX_DEPENDENCY_ROWS, diagnostics);
    check_bound("dependency observations", input.observations.len(), MAX_DEPENDENCY_ROWS, diagnostics);
    check_bound("registry dependency rows", input.registry_dependencies.len(), MAX_REGISTRY_ROWS, diagnostics);
    check_bound(
        "registry dependency observations",
        input.registry_observations.len(),
        MAX_REGISTRY_ROWS,
        diagnostics,
    );
    check_bound(
        "resolved package identities",
        input.resolved_package_identities.len(),
        MAX_DEPENDENCY_ROWS,
        diagnostics,
    );
    check_bound("archive receipts", input.archive_receipts.len(), MAX_ARCHIVE_RECEIPTS, diagnostics);
    check_bound("archive observations", input.archive_observations.len(), MAX_ARCHIVE_RECEIPTS, diagnostics);
    check_bound(
        "notice artifacts",
        input.distribution.notice_artifacts.len(),
        MAX_DISTRIBUTION_ARTIFACTS,
        diagnostics,
    );
    check_bound(
        "source export artifacts",
        input.distribution.source_export_artifacts.len(),
        MAX_DISTRIBUTION_ARTIFACTS,
        diagnostics,
    );
    for receipt in &input.archive_receipts {
        check_bound(
            &format!("archive evidence files for {}", receipt.id),
            receipt.evidence_files.len(),
            MAX_EVIDENCE_FILES_PER_RECEIPT,
            diagnostics,
        );
    }
}

fn check_bound(
    subject: &str,
    observed: usize,
    maximum: usize,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    if observed <= maximum {
        return;
    }
    push_diagnostic(
        diagnostics,
        DiagnosticCode::BoundExceeded,
        subject,
        format!("observed {observed} entries; maximum is {maximum}"),
    );
}

pub(super) fn validate_dependency_rows(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let observations = observation_index(&input.observations, diagnostics);
    let mut manifest_dependencies = alloc::collections::BTreeSet::new();
    let mut package_identities =
        alloc::collections::BTreeMap::<(String, String), alloc::collections::BTreeSet<(String, String)>>::new();

    for expectation in &input.dependencies {
        validate_expectation(expectation, diagnostics);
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
        validate_pins(expectation, observation, diagnostics);
        validate_nix_and_package(expectation, observation, diagnostics);
    }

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

fn validate_expectation(
    expectation: &DependencyExpectation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let required_fields = [
        expectation.manifest_dependency.as_str(),
        expectation.package_name.as_str(),
        expectation.package_version.as_str(),
        expectation.source_coordinate.as_str(),
        expectation.nix_input.as_str(),
    ];
    if required_fields.iter().any(|field| field.trim().is_empty()) {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidSourceRow,
            &expectation.manifest_dependency,
            "source row contains an empty required field",
        );
    }
    if !is_exact_revision(&expectation.immutable_revision) {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::FloatingRevision,
            &expectation.manifest_dependency,
            format!("immutable revision must be {SHA1_HEX_LENGTH} lowercase hexadecimal characters"),
        );
    }
    let is_transport_valid = match expectation.transport_policy {
        TransportPolicy::Https => expectation.source_coordinate.starts_with(REQUIRED_HTTPS_PREFIX),
        TransportPolicy::PrivateRadicle => {
            expectation.source_coordinate.starts_with(REQUIRED_RADICLE_PREFIX)
                && !expectation.nix_input.trim().is_empty()
        }
        TransportPolicy::SshPinnedWithNixArchive => {
            expectation.source_coordinate.starts_with("ssh://git@github.com/")
                && !expectation.nix_input.trim().is_empty()
        }
        TransportPolicy::CratesIo => false,
    };
    if expectation.source_kind != SourceKind::Git || !is_transport_valid {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidSourceRow,
            &expectation.manifest_dependency,
            "release Git source transport does not match its reviewed HTTPS or pinned-SSH-with-Nix policy",
        );
    }
}

/// Manifest and lock pins of one observed row.
fn validate_pins(
    expectation: &DependencyExpectation,
    observation: &DependencyObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let subject = expectation.manifest_dependency.as_str();
    let pins = [
        (
            DiagnosticCode::ManifestDrift,
            "manifest source coordinate",
            &expectation.source_coordinate,
            &observation.manifest_source_coordinate,
        ),
        (
            DiagnosticCode::ManifestDrift,
            "manifest revision",
            &expectation.immutable_revision,
            &observation.manifest_revision,
        ),
        (
            DiagnosticCode::LockDrift,
            "lock source coordinate",
            &expectation.source_coordinate,
            &observation.lock_source_coordinate,
        ),
        (
            DiagnosticCode::LockDrift,
            "lock revision",
            &expectation.immutable_revision,
            &observation.lock_revision,
        ),
    ];
    for (code, field, expected, observed) in pins {
        compare_required(
            FieldComparison {
                code,
                subject,
                field,
                expected,
                observed: observed.as_deref(),
            },
            diagnostics,
        );
    }
}

/// Nix input, Nix revision, and package identity of one observed row.
fn validate_nix_and_package(
    expectation: &DependencyExpectation,
    observation: &DependencyObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    if expectation.nix_input != observation.nix_input {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::NixDrift,
            &expectation.manifest_dependency,
            format!("expected Nix input {}, observed {}", expectation.nix_input, observation.nix_input),
        );
    }
    compare_required(
        FieldComparison {
            code: DiagnosticCode::NixDrift,
            subject: &expectation.manifest_dependency,
            field: "Nix revision",
            expected: &expectation.immutable_revision,
            observed: observation.nix_revision.as_deref(),
        },
        diagnostics,
    );
    if expectation.package_name != observation.package_name
        || expectation.package_version != observation.package_version
    {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidSourceRow,
            &expectation.manifest_dependency,
            format!(
                "expected package {}@{}, observed {}@{}",
                expectation.package_name,
                expectation.package_version,
                observation.package_name,
                observation.package_version
            ),
        );
    }
}
