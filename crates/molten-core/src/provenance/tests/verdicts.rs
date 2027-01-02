//! Validator admission and fail-closed cases over the shared valid fixture.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.project.reproducible_dependencies.fixtures.positive]
// r[verify molten.project.agpl_distribution_profile.contract]
#[test]
fn exact_pins_canonical_valence_archives_and_agpl_profile_pass() {
    let first = validate_release_dependencies(&valid_input());
    let mut reordered = valid_input();
    reordered.dependencies.reverse();
    reordered.observations.reverse();
    reordered.archive_receipts.reverse();
    reordered.archive_observations.reverse();
    let second = validate_release_dependencies(&reordered);

    assert!(first.is_valid());
    assert!(second.is_valid());
    assert_eq!(first.canonical_material, second.canonical_material);
}

// r[verify molten.project.reproducible_dependencies.fixtures.negative]
#[test]
fn exact_ssh_pin_with_matching_nix_archive_passes() {
    let mut input = valid_input();
    let source = "ssh://git@github.com/OnixResearch/basalt.git".to_owned();
    input.dependencies[0].source_coordinate = source.clone();
    input.dependencies[0].transport_policy = TransportPolicy::SshPinnedWithNixArchive;
    input.observations[1].manifest_source_coordinate = Some(source.clone());
    input.observations[1].lock_source_coordinate = Some(source.clone());
    input.resolved_package_identities[0].source_coordinate = source;

    assert!(validate_release_dependencies(&input).is_valid());
}

#[test]
fn private_radicle_pin_requires_its_exact_transport_policy() {
    let mut admitted = valid_input();
    admitted.dependencies[0].source_coordinate = EXECUTABLE_EXTENT_SOURCE.to_owned();
    admitted.dependencies[0].immutable_revision = EXECUTABLE_EXTENT_REVISION.to_owned();
    admitted.dependencies[0].transport_policy = TransportPolicy::PrivateRadicle;
    admitted.dependencies[0].disposition = ReleaseDisposition::OptionalRuntime;
    admitted.observations[1].manifest_source_coordinate = Some(EXECUTABLE_EXTENT_SOURCE.to_owned());
    admitted.observations[1].manifest_revision = Some(EXECUTABLE_EXTENT_REVISION.to_owned());
    admitted.observations[1].lock_source_coordinate = Some(EXECUTABLE_EXTENT_SOURCE.to_owned());
    admitted.observations[1].lock_revision = Some(EXECUTABLE_EXTENT_REVISION.to_owned());
    admitted.observations[1].nix_revision = Some(EXECUTABLE_EXTENT_REVISION.to_owned());
    admitted.resolved_package_identities[0].source_coordinate = EXECUTABLE_EXTENT_SOURCE.to_owned();
    admitted.resolved_package_identities[0].immutable_revision = EXECUTABLE_EXTENT_REVISION.to_owned();
    assert!(validate_release_dependencies(&admitted).is_valid());

    admitted.dependencies[0].transport_policy = TransportPolicy::Https;
    let denied = validate_release_dependencies(&admitted);
    assert!(!denied.is_valid());
    assert!(denied.diagnostics.iter().any(|item| item.code == DiagnosticCode::InvalidSourceRow));
}

#[test]
fn report_identity_binds_archive_evidence_bytes() {
    let first = validate_release_dependencies(&valid_input());
    let mut changed = valid_input();
    changed.archive_receipts[0].evidence_files[0].blake3 = ALTERNATE_EVIDENCE_DIGEST.to_owned();
    changed.archive_observations[1].evidence_files[0].blake3 = Some(ALTERNATE_EVIDENCE_DIGEST.to_owned());
    let second = validate_release_dependencies(&changed);

    assert!(first.is_valid());
    assert!(second.is_valid());
    assert_ne!(first.canonical_material, second.canonical_material);
}

#[test]
fn floating_and_drifting_sources_fail_closed() {
    // r[verify molten.wasm_component_adoption.prerequisite]
    let mut input = valid_input();
    input.dependencies[0].immutable_revision = "main".to_owned();
    input.observations[0].lock_revision = Some(DRIFT_REVISION.to_owned());
    input.observations[0].nix_revision = None;
    let report = validate_release_dependencies(&input);

    assert!(!report.is_valid());
    assert!(report.diagnostics.iter().any(|item| item.code == DiagnosticCode::FloatingRevision));
    let drift = report
        .diagnostics
        .iter()
        .find(|item| item.code == DiagnosticCode::LockDrift)
        .expect("lock drift diagnostic");
    assert_eq!(drift.rule_id, "release-dependency/lock-drift");
    assert!(drift.supporting_facts.iter().any(|fact| fact.contains("expectation:")));
    assert!(drift.supporting_facts.iter().any(|fact| fact.contains("observation:")));
    assert!(report.diagnostics.iter().any(|item| item.code == DiagnosticCode::NixDrift));
}

#[test]
fn noncanonical_and_duplicate_valence_sources_fail_closed() {
    let mut input = valid_input();
    let hosted = dependency(DependencySpec {
        manifest_dependency: "legacy-octet",
        package_name: REQUIRED_CANONICAL_VALENCE_PACKAGE,
        package_version: "0.1.0",
        source: "https://github.com/OnixResearch/octet.git",
        revision: OCTET_REVISION,
        nix_input: "octet-cutover-src",
    });
    input.observations.push(observation(&hosted));
    input.resolved_package_identities.push(ResolvedPackageIdentity {
        package_name: hosted.package_name.clone(),
        package_version: hosted.package_version.clone(),
        source_coordinate: hosted.source_coordinate.clone(),
        immutable_revision: hosted.immutable_revision.clone(),
    });
    input.dependencies.push(hosted);
    let report = validate_release_dependencies(&input);

    assert!(!report.is_valid());
    assert!(report.diagnostics.iter().any(|item| item.code == DiagnosticCode::DuplicatePackageIdentity));
    assert!(report.diagnostics.iter().any(|item| item.code == DiagnosticCode::NonCanonicalValence));
}

#[test]
fn stale_archives_and_incomplete_distribution_evidence_fail_closed() {
    let mut input = valid_input();
    input.archive_observations[0].archive_present = false;
    input.archive_observations[0].evidence_files[0].blake3 = Some(DRIFT_REVISION.to_owned());
    input.distribution_observation.present_artifacts.clear();
    input.distribution.non_claims.clear();
    input.distribution.source_export_artifacts.push("../outside-source".to_owned());
    let report = validate_release_dependencies(&input);

    assert!(!report.is_valid());
    let missing = report
        .diagnostics
        .iter()
        .find(|item| item.code == DiagnosticCode::MissingArchiveReceipt)
        .expect("missing archive diagnostic");
    assert_eq!(missing.rule_id, "release-dependency/missing-archive-receipt");
    assert!(missing.supporting_facts.iter().any(|fact| fact.contains("archive_present=false")));
    assert!(report.diagnostics.iter().any(|item| item.code == DiagnosticCode::InvalidArchiveReceipt));
    assert!(report.diagnostics.iter().any(|item| item.code == DiagnosticCode::MissingDistributionArtifact));
    assert!(report.diagnostics.iter().any(|item| item.code == DiagnosticCode::InvalidDistributionProfile));
}

#[test]
fn unsupported_transport_and_unprofiled_git_dependency_fail_closed() {
    let mut input = valid_input();
    input.dependencies[0].source_coordinate = "ssh://git@github.com/OnixResearch/basalt.git".to_owned();
    input.dependencies[0].transport_policy = TransportPolicy::Https;
    input.unprofiled_git_dependencies.push("floating-helper".to_owned());
    let report = validate_release_dependencies(&input);

    assert!(!report.is_valid());
    assert!(report.diagnostics.iter().any(|item| item.code == DiagnosticCode::InvalidSourceRow));
    assert!(report.diagnostics.iter().any(|item| item.code == DiagnosticCode::UnprofiledGitDependency));
}
