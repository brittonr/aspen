//! Reviewed crates.io pins checked against root-manifest and Cargo.lock observations.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[cfg(test)]
mod tests;

use super::*;

const CRATES_IO_SOURCE_COORDINATE: &str = "registry+https://github.com/rust-lang/crates.io-index";
const SHA256_HEX_LENGTH: usize = 64;
const EXACT_VERSION_OPERATOR: &str = "=";

// r[impl aspen.marble_store.pinning]
pub(super) fn validate_registry_rows(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let observations = registry_observation_index(&input.registry_observations, diagnostics);
    let git_dependencies: alloc::collections::BTreeSet<&str> =
        input.dependencies.iter().map(|row| row.manifest_dependency.as_str()).collect();
    let mut registry_dependencies = alloc::collections::BTreeSet::new();

    for expectation in &input.registry_dependencies {
        validate_registry_expectation(expectation, diagnostics);
        let manifest_dependency = expectation.manifest_dependency.as_str();
        if git_dependencies.contains(manifest_dependency) {
            push_diagnostic(
                diagnostics,
                DiagnosticCode::DuplicateDependency,
                manifest_dependency,
                "manifest dependency is declared by both a Git row and a registry row",
            );
        }
        if !registry_dependencies.insert(manifest_dependency) {
            push_diagnostic(
                diagnostics,
                DiagnosticCode::DuplicateDependency,
                manifest_dependency,
                "registry dependency appears more than once in the release profile",
            );
        }
        let Some(observation) = observations.get(manifest_dependency) else {
            push_diagnostic(
                diagnostics,
                DiagnosticCode::MissingSourceRow,
                manifest_dependency,
                "manifest and lock observations are missing for the registry pin",
            );
            continue;
        };
        validate_manifest_entry(expectation, observation, diagnostics);
        validate_lock_entry(expectation, observation, diagnostics);
    }
}

fn registry_observation_index<'a>(
    observations: &'a [RegistryDependencyObservation],
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) -> alloc::collections::BTreeMap<&'a str, &'a RegistryDependencyObservation> {
    let mut index = alloc::collections::BTreeMap::new();
    for observation in observations {
        if index.insert(observation.manifest_dependency.as_str(), observation).is_some() {
            push_diagnostic(
                diagnostics,
                DiagnosticCode::DuplicateDependency,
                &observation.manifest_dependency,
                "registry dependency observation appears more than once",
            );
        }
    }
    index
}

fn validate_registry_expectation(
    expectation: &RegistryDependencyExpectation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    if expectation.manifest_dependency.trim().is_empty()
        || expectation.package_name.trim().is_empty()
        || expectation.package_version.trim().is_empty()
    {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidSourceRow,
            &expectation.manifest_dependency,
            "registry row contains an empty required field",
        );
    }
    if expectation.source_kind != SourceKind::CratesIo
        || expectation.transport_policy != TransportPolicy::CratesIo
        || expectation.source_coordinate != CRATES_IO_SOURCE_COORDINATE
    {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidSourceRow,
            &expectation.manifest_dependency,
            format!("registry row must use crates.io source kind, transport, and {CRATES_IO_SOURCE_COORDINATE}"),
        );
    }
    if !is_sha256_hex(&expectation.checksum) {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::FloatingRevision,
            &expectation.manifest_dependency,
            format!("registry checksum must be {SHA256_HEX_LENGTH} lowercase hexadecimal characters"),
        );
    }
    let is_development_plane = expectation.plane == DependencyPlane::Development;
    let is_development_disposition = expectation.disposition == ReleaseDisposition::Development;
    if is_development_plane != is_development_disposition {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidSourceRow,
            &expectation.manifest_dependency,
            format!(
                "registry plane {:?} disagrees with release disposition {:?}",
                expectation.plane, expectation.disposition
            ),
        );
    }
}

/// Manifest table, exact version requirement, and optional flag of one observed pin.
fn validate_manifest_entry(
    expectation: &RegistryDependencyExpectation,
    observation: &RegistryDependencyObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let subject = expectation.manifest_dependency.as_str();
    let expected_table = plane_manifest_table(expectation.plane);
    match observation.manifest_table {
        Some(table) if table == expected_table => {}
        Some(table) => push_diagnostic(
            diagnostics,
            DiagnosticCode::PlaneDrift,
            subject,
            format!("{:?} plane requires manifest table {expected_table:?}, observed {table:?}", expectation.plane),
        ),
        None => push_diagnostic(
            diagnostics,
            DiagnosticCode::ManifestDrift,
            subject,
            "registry dependency is absent from the root manifest",
        ),
    }
    compare_required(
        FieldComparison {
            code: DiagnosticCode::FloatingVersion,
            subject,
            field: "manifest version requirement",
            expected: &format!("{EXACT_VERSION_OPERATOR}{}", expectation.package_version),
            observed: observation.manifest_version_requirement.as_deref(),
        },
        diagnostics,
    );
    let is_expected_optional = expectation.disposition == ReleaseDisposition::OptionalRuntime;
    if observation.is_manifest_optional != is_expected_optional {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::ManifestDrift,
            subject,
            format!(
                "manifest optional flag is {}, release disposition {:?} requires {is_expected_optional}",
                observation.is_manifest_optional, expectation.disposition
            ),
        );
    }
}

/// Cargo.lock version, source, and checksum of one observed pin.
fn validate_lock_entry(
    expectation: &RegistryDependencyExpectation,
    observation: &RegistryDependencyObservation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let pins = [
        ("lock package version", &expectation.package_version, &observation.lock_package_version),
        ("lock source coordinate", &expectation.source_coordinate, &observation.lock_source_coordinate),
        ("lock checksum", &expectation.checksum, &observation.lock_checksum),
    ];
    for (field, expected, observed) in pins {
        compare_required(
            FieldComparison {
                code: DiagnosticCode::LockDrift,
                subject: &expectation.manifest_dependency,
                field,
                expected,
                observed: observed.as_deref(),
            },
            diagnostics,
        );
    }
}

fn plane_manifest_table(plane: DependencyPlane) -> ManifestTable {
    match plane {
        DependencyPlane::Implementation => ManifestTable::Dependencies,
        DependencyPlane::Development => ManifestTable::DevDependencies,
    }
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == SHA256_HEX_LENGTH && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(super) fn registry_material_rows(input: &ReleaseDependencyInput) -> Vec<String> {
    let mut rows =
        Vec::with_capacity(input.registry_dependencies.len().saturating_add(input.registry_observations.len()));
    rows.extend(input.registry_dependencies.iter().map(|row| {
        format!(
            "registry\t{}\t{}\t{}\t{:?}\t{}\t{}\t{:?}\t{:?}\t{:?}",
            row.manifest_dependency,
            row.package_name,
            row.package_version,
            row.source_kind,
            row.source_coordinate,
            row.checksum,
            row.transport_policy,
            row.plane,
            row.disposition
        )
    }));
    rows.extend(input.registry_observations.iter().map(|row| {
        format!(
            "registry-observation\t{}\t{:?}\t{:?}\t{}\t{:?}\t{:?}\t{:?}",
            row.manifest_dependency,
            row.manifest_table,
            row.manifest_version_requirement,
            row.is_manifest_optional,
            row.lock_package_version,
            row.lock_source_coordinate,
            row.lock_checksum
        )
    }));
    rows
}
