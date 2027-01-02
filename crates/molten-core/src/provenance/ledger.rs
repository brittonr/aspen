//! Canonical report material: sorted, deduplicated rows over the input and its diagnostics.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn canonical_report_material(
    input: &ReleaseDependencyInput,
    diagnostics: &[ReleaseDependencyDiagnostic],
) -> String {
    let mut rows = dependency_material_rows(input);
    rows.extend(registry::catalog_material_rows(input));
    rows.extend(archive_material_rows(input));
    rows.extend(distribution_material_rows(input));
    rows.extend(diagnostics.iter().map(|diagnostic| {
        format!("diagnostic\t{:?}\t{}\t{}", diagnostic.code, diagnostic.subject, diagnostic.message)
    }));
    rows.sort();
    rows.dedup();
    let mut material = rows.join("\n");
    material.push('\n');
    material
}

fn dependency_material_rows(input: &ReleaseDependencyInput) -> Vec<String> {
    let mut rows: Vec<String> = input
        .dependencies
        .iter()
        .map(|row| {
            format!(
                "dependency\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{:?}",
                row.manifest_dependency,
                row.package_name,
                row.package_version,
                row.source_coordinate,
                row.immutable_revision,
                row.nix_input,
                row.transport_policy,
                row.disposition
            )
        })
        .collect();
    rows.extend(input.observations.iter().map(|row| {
        format!(
            "observation\t{}\t{}\t{}\t{:?}\t{:?}\t{:?}\t{:?}\t{}\t{:?}",
            row.manifest_dependency,
            row.package_name,
            row.package_version,
            row.manifest_source_coordinate,
            row.manifest_revision,
            row.lock_source_coordinate,
            row.lock_revision,
            row.nix_input,
            row.nix_revision
        )
    }));
    rows.extend(input.resolved_package_identities.iter().map(|identity| {
        format!(
            "resolved\t{}\t{}\t{}\t{}",
            identity.package_name, identity.package_version, identity.source_coordinate, identity.immutable_revision
        )
    }));
    rows.extend(input.unprofiled_git_dependencies.iter().map(|dependency| format!("unprofiled\t{dependency}")));
    debug_assert!(rows.len() >= input.dependencies.len());
    debug_assert_eq!(
        rows.len(),
        input
            .dependencies
            .len()
            .saturating_add(input.observations.len())
            .saturating_add(input.resolved_package_identities.len())
            .saturating_add(input.unprofiled_git_dependencies.len())
    );
    rows
}

fn archive_material_rows(input: &ReleaseDependencyInput) -> Vec<String> {
    let mut rows = Vec::with_capacity(input.archive_receipts.len().saturating_add(input.archive_observations.len()));
    for receipt in &input.archive_receipts {
        rows.push(format!(
            "archive\t{}\t{}\t{}\t{}\t{}\t{}",
            receipt.id,
            receipt.source_coordinate,
            receipt.source_revision,
            receipt.nix_input,
            receipt.archive_path,
            receipt.status
        ));
        rows.extend(
            receipt
                .evidence_files
                .iter()
                .map(|file| format!("archive-evidence\t{}\t{}\t{}", receipt.id, file.relative_path, file.blake3)),
        );
        rows.extend(
            receipt.non_claims.iter().map(|non_claim| format!("archive-non-claim\t{}\t{non_claim}", receipt.id)),
        );
    }
    for observation in &input.archive_observations {
        rows.push(format!(
            "archive-observation\t{}\t{:?}\t{}",
            observation.id, observation.nix_revision, observation.archive_present
        ));
        rows.extend(observation.evidence_files.iter().map(|file| {
            format!("archive-evidence-observation\t{}\t{}\t{:?}", observation.id, file.relative_path, file.blake3)
        }));
    }
    debug_assert!(rows.len() >= input.archive_receipts.len().saturating_add(input.archive_observations.len()));
    debug_assert!(rows.iter().all(|row| row.starts_with("archive")));
    rows
}

fn distribution_material_rows(input: &ReleaseDependencyInput) -> Vec<String> {
    let mut rows = vec![format!(
        "distribution\t{}\t{}\t{}",
        input.distribution.license, input.distribution.source_coordinate, input.distribution.source_revision
    )];
    rows.extend(
        input
            .distribution
            .notice_artifacts
            .iter()
            .map(|artifact| format!("distribution-notice\t{artifact}")),
    );
    rows.extend(
        input
            .distribution
            .source_export_artifacts
            .iter()
            .map(|artifact| format!("distribution-source\t{artifact}")),
    );
    rows.extend(input.distribution.non_claims.iter().map(|non_claim| format!("distribution-non-claim\t{non_claim}")));
    rows.extend(
        input
            .distribution_observation
            .present_artifacts
            .iter()
            .map(|artifact| format!("distribution-present\t{artifact}")),
    );
    debug_assert!(!rows.is_empty());
    debug_assert!(rows.iter().all(|row| row.starts_with("distribution")));
    rows
}
