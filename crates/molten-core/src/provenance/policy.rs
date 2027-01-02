//! Resolved-graph identity, unprofiled Git dependency, canonical Valence, and AGPL distribution
//! checks.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_resolved_package_identities(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let mut sources =
        alloc::collections::BTreeMap::<(String, String), alloc::collections::BTreeSet<(String, String)>>::new();
    for identity in &input.resolved_package_identities {
        sources
            .entry((identity.package_name.clone(), identity.package_version.clone()))
            .or_default()
            .insert((identity.source_coordinate.clone(), identity.immutable_revision.clone()));
    }
    for ((package_name, package_version), source_set) in &sources {
        if source_set.len() <= 1 {
            continue;
        }
        push_diagnostic(
            diagnostics,
            DiagnosticCode::DuplicatePackageIdentity,
            format!("{package_name}@{package_version}"),
            format!("resolved graph contains distinct source identities: {source_set:?}"),
        );
    }
    debug_assert!(sources.len() <= input.resolved_package_identities.len());
    debug_assert!(sources.values().all(|set| !set.is_empty()));
}

pub(super) fn validate_unprofiled_dependencies(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let mut dependencies = input.unprofiled_git_dependencies.clone();
    dependencies.sort();
    dependencies.dedup();
    for dependency in dependencies {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::UnprofiledGitDependency,
            &dependency,
            "Git dependency is not declared by the reviewed release profile",
        );
    }
}

pub(super) fn validate_canonical_valence(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let valence_rows: Vec<&DependencyExpectation> = input
        .dependencies
        .iter()
        .filter(|row| row.package_name == REQUIRED_CANONICAL_VALENCE_PACKAGE)
        .collect();
    if valence_rows.len() != 1 {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::NonCanonicalValence,
            REQUIRED_CANONICAL_VALENCE_PACKAGE,
            format!("expected exactly one canonical Valence dependency row, observed {}", valence_rows.len()),
        );
        return;
    }
    validate_valence_row(input, valence_rows[0], diagnostics);
    validate_resolved_valence(input, diagnostics);
}

fn validate_valence_row(
    input: &ReleaseDependencyInput,
    row: &DependencyExpectation,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    if row.source_coordinate != input.canonical_valence.source_coordinate
        || row.immutable_revision != input.canonical_valence.immutable_revision
    {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::NonCanonicalValence,
            REQUIRED_CANONICAL_VALENCE_PACKAGE,
            format!(
                "expected canonical source {}#{}, observed {}#{}",
                input.canonical_valence.source_coordinate,
                input.canonical_valence.immutable_revision,
                row.source_coordinate,
                row.immutable_revision
            ),
        );
    }
}

fn validate_resolved_valence(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let resolved_valence: Vec<&ResolvedPackageIdentity> = input
        .resolved_package_identities
        .iter()
        .filter(|identity| identity.package_name == REQUIRED_CANONICAL_VALENCE_PACKAGE)
        .collect();
    if resolved_valence.len() != 1
        || resolved_valence[0].source_coordinate != input.canonical_valence.source_coordinate
        || resolved_valence[0].immutable_revision != input.canonical_valence.immutable_revision
    {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::NonCanonicalValence,
            REQUIRED_CANONICAL_VALENCE_PACKAGE,
            "resolved graph must contain exactly one accepted standalone Valence source",
        );
    }
}

pub(super) fn validate_distribution(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    validate_distribution_source(&input.distribution, diagnostics);
    validate_distribution_non_claims(&input.distribution, diagnostics);
    validate_distribution_artifacts(input, diagnostics);
}

fn validate_distribution_source(
    profile: &DistributionProfile,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let has_invalid_source = profile.license != REQUIRED_AGPL_LICENSE
        || !profile.source_coordinate.starts_with(REQUIRED_HTTPS_PREFIX)
        || !is_exact_revision(&profile.source_revision);
    let has_missing_artifacts = profile.notice_artifacts.is_empty() || profile.source_export_artifacts.is_empty();
    if has_invalid_source || has_missing_artifacts {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidDistributionProfile,
            "distribution",
            "AGPL profile must bind license, HTTPS source, exact revision, notices, and source exports",
        );
    }
}

fn validate_distribution_non_claims(
    profile: &DistributionProfile,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let non_claims = profile.non_claims.join(" ").to_ascii_lowercase();
    if !non_claims.contains(LEGAL_ADVICE_NON_CLAIM) || !non_claims.contains(UNIVERSAL_COMPLIANCE_NON_CLAIM) {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidDistributionProfile,
            "distribution",
            "distribution profile must retain legal-advice and universal-compliance non-claims",
        );
    }
}

fn validate_distribution_artifacts(
    input: &ReleaseDependencyInput,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    let required_artifacts =
        input.distribution.notice_artifacts.iter().chain(input.distribution.source_export_artifacts.iter());
    for artifact in required_artifacts {
        validate_one_distribution_artifact(artifact, &input.distribution_observation.present_artifacts, diagnostics);
    }
}

fn validate_one_distribution_artifact(
    artifact: &str,
    present_artifacts: &alloc::collections::BTreeSet<String>,
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
) {
    if !is_safe_relative_path(artifact) {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidDistributionProfile,
            artifact,
            "distribution artifact path must be safe and repository-relative",
        );
    } else if !present_artifacts.contains(artifact) {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::MissingDistributionArtifact,
            artifact,
            "configured distribution artifact is missing",
        );
    }
}
