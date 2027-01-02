//! Reviewed Git expectation, manifest/lock pin, and Nix/package validation helpers.

use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_expectation(
    expectation: &DependencyExpectation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    validate_expectation_fields(expectation, diagnostics);
    validate_expectation_transport(expectation, diagnostics);
}

fn validate_expectation_fields(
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
    validate_expectation_revision(expectation, diagnostics);
}

fn validate_expectation_revision(
    expectation: &DependencyExpectation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    if !is_exact_revision(&expectation.immutable_revision) {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::FloatingRevision,
            &expectation.manifest_dependency,
            format!("immutable revision must be {SHA1_HEX_LENGTH} lowercase hexadecimal characters"),
        );
    }
}

fn validate_expectation_transport(
    expectation: &DependencyExpectation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    if expectation.source_kind != SourceKind::Git || !is_valid_git_transport(expectation) {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidSourceRow,
            &expectation.manifest_dependency,
            "release Git source transport does not match its reviewed HTTPS or pinned-SSH-with-Nix policy",
        );
    }
}

fn is_valid_git_transport(expectation: &DependencyExpectation) -> bool {
    match expectation.transport_policy {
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
    }
}

/// Manifest and lock pins of one observed row.
pub(super) fn validate_manifest_and_lock(
    expectation: &DependencyExpectation,
    observation: &DependencyObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    validate_pin_pair(
        DiagnosticCode::ManifestDrift,
        expectation,
        ("manifest source coordinate", observation.manifest_source_coordinate.as_deref()),
        ("manifest revision", observation.manifest_revision.as_deref()),
        diagnostics,
    );
    validate_pin_pair(
        DiagnosticCode::LockDrift,
        expectation,
        ("lock source coordinate", observation.lock_source_coordinate.as_deref()),
        ("lock revision", observation.lock_revision.as_deref()),
        diagnostics,
    );
}

fn validate_pin_pair(
    code: DiagnosticCode,
    expectation: &DependencyExpectation,
    source_pin: (&str, Option<&str>),
    revision_pin: (&str, Option<&str>),
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let subject = expectation.manifest_dependency.as_str();
    let pairs = [
        (source_pin.0, &expectation.source_coordinate, source_pin.1),
        (revision_pin.0, &expectation.immutable_revision, revision_pin.1),
    ];
    for (field, expected, observed) in pairs {
        compare_required(
            FieldComparison {
                code,
                subject,
                field,
                expected,
                observed,
            },
            diagnostics,
        );
    }
}

/// Nix input, Nix revision, and package identity of one observed row.
pub(super) fn validate_nix_and_package(
    expectation: &DependencyExpectation,
    observation: &DependencyObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    validate_nix_bindings(expectation, observation, diagnostics);
    validate_package_identity(expectation, observation, diagnostics);
}

fn validate_nix_bindings(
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
    validate_nix_revision(expectation, observation, diagnostics);
}

fn validate_nix_revision(
    expectation: &DependencyExpectation,
    observation: &DependencyObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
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
}

fn validate_package_identity(
    expectation: &DependencyExpectation,
    observation: &DependencyObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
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
