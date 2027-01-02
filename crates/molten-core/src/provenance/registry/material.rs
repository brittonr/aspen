use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(in super::super) fn catalog_rows(input: &ReleaseDependencyInput) -> Vec<String> {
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
    debug_assert_eq!(rows.len(), input.registry_dependencies.len().saturating_add(input.registry_observations.len()));
    debug_assert!(rows.iter().all(|row| row.starts_with("registry")));
    rows
}
