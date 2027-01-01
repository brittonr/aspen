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
    for ((package_name, package_version), source_set) in sources {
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
    let row = valence_rows[0];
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
    let profile = &input.distribution;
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
    let non_claims = profile.non_claims.join(" ").to_ascii_lowercase();
    if !non_claims.contains(LEGAL_ADVICE_NON_CLAIM) || !non_claims.contains(UNIVERSAL_COMPLIANCE_NON_CLAIM) {
        push_diagnostic(
            diagnostics,
            DiagnosticCode::InvalidDistributionProfile,
            "distribution",
            "distribution profile must retain legal-advice and universal-compliance non-claims",
        );
    }

    let required_artifacts = profile.notice_artifacts.iter().chain(profile.source_export_artifacts.iter());
    for artifact in required_artifacts {
        if !is_safe_relative_path(artifact) {
            push_diagnostic(
                diagnostics,
                DiagnosticCode::InvalidDistributionProfile,
                artifact,
                "distribution artifact path must be safe and repository-relative",
            );
            continue;
        }
        if input.distribution_observation.present_artifacts.contains(artifact) {
            continue;
        }
        push_diagnostic(
            diagnostics,
            DiagnosticCode::MissingDistributionArtifact,
            artifact,
            "configured distribution artifact is missing",
        );
    }
}
