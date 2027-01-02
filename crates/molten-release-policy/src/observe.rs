const GIT_SOURCE_PREFIX: &str = "git+";
const REVISION_FRAGMENT_SEPARATOR: char = '#';
const SOURCE_QUERY_SEPARATOR: char = '?';
const MAX_EVIDENCE_FILE_BYTES: u64 = 1_048_576;
const MANIFEST_TABLES: [(&str, molten_core::release_dependency::ManifestTable); 3] = [
    ("dependencies", molten_core::release_dependency::ManifestTable::Dependencies),
    ("dev-dependencies", molten_core::release_dependency::ManifestTable::DevDependencies),
    ("build-dependencies", molten_core::release_dependency::ManifestTable::BuildDependencies),
];

pub struct RepositoryObservation {
    pub dependencies: Vec<molten_core::release_dependency::DependencyObservation>,
    pub registry_dependencies: Vec<molten_core::release_dependency::RegistryDependencyObservation>,
    pub resolved_package_identities: Vec<molten_core::release_dependency::ResolvedPackageIdentity>,
    pub unprofiled_git_dependencies: Vec<String>,
    pub archive_receipts: Vec<molten_core::release_dependency::ArchiveReceiptObservation>,
    pub distribution: molten_core::release_dependency::DistributionObservation,
}

pub fn repository_observation(
    root: &std::path::Path,
    profile: &crate::declared::Profile,
    evidence_sources: &std::collections::BTreeMap<String, std::path::PathBuf>,
) -> Result<RepositoryObservation, String> {
    let manifest = parse_toml_file(&root.join("Cargo.toml"))?;
    let lock = parse_toml_file(&root.join("Cargo.lock"))?;
    let flake_lock = parse_json_file(&root.join("flake.lock"))?;
    let registry_dependencies = profile
        .registry_dependencies
        .iter()
        .map(|row| registry_dependency_observation(row, &manifest, &lock))
        .collect();
    let archive_receipts = archive_observations(profile, &flake_lock, evidence_sources)?;
    Ok(RepositoryObservation {
        dependencies: dependency_observations(profile, &manifest, &lock, &flake_lock),
        registry_dependencies,
        resolved_package_identities: resolved_git_identities(&lock),
        unprofiled_git_dependencies: unprofiled_git_dependencies(profile, &manifest),
        archive_receipts,
        distribution: distribution_observation(root, profile),
    })
}

fn parse_toml_file(path: &std::path::Path) -> Result<toml::Value, String> {
    let contents = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    toml::from_str(&contents).map_err(|error| format!("{}: {error}", path.display()))
}

fn parse_json_file(path: &std::path::Path) -> Result<serde_json::Value, String> {
    let contents = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&contents).map_err(|error| format!("{}: {error}", path.display()))
}

fn dependency_observations(
    profile: &crate::declared::Profile,
    manifest: &toml::Value,
    lock: &toml::Value,
    flake_lock: &serde_json::Value,
) -> Vec<molten_core::release_dependency::DependencyObservation> {
    profile
        .dependencies
        .iter()
        .map(|row| dependency_observation(row, manifest, lock, flake_lock))
        .collect()
}

fn dependency_observation(
    row: &crate::declared::DependencyRow,
    manifest: &toml::Value,
    lock: &toml::Value,
    flake_lock: &serde_json::Value,
) -> molten_core::release_dependency::DependencyObservation {
    let manifest_entry = manifest_dependency(manifest, row);
    let manifest_source_coordinate =
        manifest_entry.and_then(|entry| entry.get("git")).and_then(toml::Value::as_str).map(str::to_owned);
    let manifest_revision =
        manifest_entry.and_then(|entry| entry.get("rev")).and_then(toml::Value::as_str).map(str::to_owned);
    let lock_identity = find_lock_identity(lock, LockQuery {
        package_name: &row.package_name,
        package_version: &row.package_version,
    });
    let package_version = lock_identity
        .as_ref()
        .map_or_else(|| row.package_version.clone(), |identity| identity.package_version.clone());
    let package_name = lock_identity
        .as_ref()
        .map_or_else(|| row.package_name.clone(), |identity| identity.package_name.clone());
    debug_assert!(manifest_revision.is_none() || manifest_entry.is_some());
    debug_assert!(manifest_source_coordinate.is_none() || manifest_entry.is_some());
    molten_core::release_dependency::DependencyObservation {
        manifest_dependency: row.manifest_dependency.clone(),
        package_name,
        package_version,
        manifest_source_coordinate,
        manifest_revision,
        lock_source_coordinate: lock_identity.as_ref().map(|identity| identity.source_coordinate.clone()),
        lock_revision: lock_identity.as_ref().map(|identity| identity.immutable_revision.clone()),
        nix_input: row.nix_input.clone(),
        nix_revision: flake_input_revision(flake_lock, &row.nix_input),
    }
}

fn manifest_dependency<'a>(manifest: &'a toml::Value, row: &crate::declared::DependencyRow) -> Option<&'a toml::Table> {
    let section = match row.disposition.as_str() {
        "runtime" | "optional-runtime" => "dependencies",
        "development" => "dev-dependencies",
        _ => return None,
    };
    manifest
        .get(section)
        .and_then(toml::Value::as_table)
        .and_then(|dependencies| dependencies.get(&row.manifest_dependency))
        .and_then(toml::Value::as_table)
}

fn registry_dependency_observation(
    row: &crate::declared::RegistryDependencyRow,
    manifest: &toml::Value,
    lock: &toml::Value,
) -> molten_core::release_dependency::RegistryDependencyObservation {
    let manifest_entry = MANIFEST_TABLES.iter().find_map(|(section, table)| {
        manifest
            .get(*section)
            .and_then(toml::Value::as_table)
            .and_then(|entries| entries.get(&row.manifest_dependency))
            .map(|entry| (*table, entry))
    });
    let manifest_version_requirement = manifest_entry.and_then(|(_, entry)| {
        entry.as_str().map(str::to_owned).or_else(|| {
            entry
                .as_table()
                .and_then(|table| table.get("version"))
                .and_then(toml::Value::as_str)
                .map(str::to_owned)
        })
    });
    let is_manifest_optional = manifest_entry
        .and_then(|(_, entry)| entry.get("optional"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false);
    let lock_package = find_lock_package(lock, LockQuery {
        package_name: &row.package_name,
        package_version: &row.package_version,
    });
    let lock_string = |key: &str| lock_package.and_then(|package| package.get(key)).and_then(toml::Value::as_str);
    debug_assert!(manifest_version_requirement.is_none() || manifest_entry.is_some());
    debug_assert!(!is_manifest_optional || manifest_entry.is_some());
    molten_core::release_dependency::RegistryDependencyObservation {
        manifest_dependency: row.manifest_dependency.clone(),
        manifest_table: manifest_entry.map(|(table, _)| table),
        manifest_version_requirement,
        is_manifest_optional,
        lock_package_version: lock_string("version").map(str::to_owned),
        lock_source_coordinate: lock_string("source").map(str::to_owned),
        lock_checksum: lock_string("checksum").map(str::to_owned),
    }
}

struct LockQuery<'a> {
    package_name: &'a str,
    package_version: &'a str,
}

fn find_lock_package<'a>(lock: &'a toml::Value, query: LockQuery<'_>) -> Option<&'a toml::Table> {
    lock.get("package")
        .and_then(toml::Value::as_array)?
        .iter()
        .filter_map(toml::Value::as_table)
        .find(|package| {
            package.get("name").and_then(toml::Value::as_str) == Some(query.package_name)
                && package.get("version").and_then(toml::Value::as_str) == Some(query.package_version)
        })
}

fn find_lock_identity(
    lock: &toml::Value,
    query: LockQuery<'_>,
) -> Option<molten_core::release_dependency::ResolvedPackageIdentity> {
    lock.get("package")
        .and_then(toml::Value::as_array)?
        .iter()
        .filter_map(parse_lock_identity)
        .find(|identity| {
            identity.package_name == query.package_name && identity.package_version == query.package_version
        })
}

fn resolved_git_identities(lock: &toml::Value) -> Vec<molten_core::release_dependency::ResolvedPackageIdentity> {
    let Some(packages) = lock.get("package").and_then(toml::Value::as_array) else {
        return Vec::new();
    };
    packages.iter().filter_map(parse_lock_identity).collect()
}

fn parse_lock_identity(package: &toml::Value) -> Option<molten_core::release_dependency::ResolvedPackageIdentity> {
    let table = package.as_table()?;
    let source = table.get("source")?.as_str()?;
    let (source_coordinate, immutable_revision) = parse_git_source(source)?;
    Some(molten_core::release_dependency::ResolvedPackageIdentity {
        package_name: table.get("name")?.as_str()?.to_owned(),
        package_version: table.get("version")?.as_str()?.to_owned(),
        source_coordinate,
        immutable_revision,
    })
}

fn parse_git_source(source: &str) -> Option<(String, String)> {
    let source = source.strip_prefix(GIT_SOURCE_PREFIX)?;
    let (coordinate_with_query, revision) = source.rsplit_once(REVISION_FRAGMENT_SEPARATOR)?;
    let coordinate = coordinate_with_query.split(SOURCE_QUERY_SEPARATOR).next().unwrap_or_default();
    if coordinate.is_empty() || revision.is_empty() {
        return None;
    }
    Some((coordinate.to_owned(), revision.to_owned()))
}

fn flake_input_revision(flake_lock: &serde_json::Value, input: &str) -> Option<String> {
    flake_lock.get("nodes")?.get(input)?.get("locked")?.get("rev")?.as_str().map(str::to_owned)
}

/// Git dependencies in any manifest table that the profile does not review, sorted and
/// deduplicated.
fn unprofiled_git_dependencies(profile: &crate::declared::Profile, manifest: &toml::Value) -> Vec<String> {
    let profiled: std::collections::BTreeSet<&str> =
        profile.dependencies.iter().map(|row| row.manifest_dependency.as_str()).collect();
    let unprofiled: std::collections::BTreeSet<&String> = MANIFEST_TABLES
        .iter()
        .filter_map(|(section, _)| manifest.get(*section).and_then(toml::Value::as_table))
        .flatten()
        .filter(|(name, value)| {
            let is_git = value.as_table().is_some_and(|table| table.contains_key("git"));
            is_git && !profiled.contains(name.as_str())
        })
        .map(|(name, _)| name)
        .collect();
    unprofiled.into_iter().cloned().collect()
}

fn archive_observations(
    profile: &crate::declared::Profile,
    flake_lock: &serde_json::Value,
    evidence_sources: &std::collections::BTreeMap<String, std::path::PathBuf>,
) -> Result<Vec<molten_core::release_dependency::ArchiveReceiptObservation>, String> {
    profile
        .archive_receipts
        .iter()
        .map(|receipt| {
            let source_root = evidence_sources
                .get(&receipt.id)
                .ok_or_else(|| format!("missing --evidence-source for {}", receipt.id))?;
            let is_archive_present = source_root.join(&receipt.archive_path).is_dir();
            let evidence_files = receipt
                .evidence_files
                .iter()
                .map(|file| molten_core::release_dependency::EvidenceFileObservation {
                    relative_path: file.relative_path.clone(),
                    blake3: hash_file(&source_root.join(&file.relative_path)).ok(),
                })
                .collect();
            Ok(molten_core::release_dependency::ArchiveReceiptObservation {
                id: receipt.id.clone(),
                nix_revision: flake_input_revision(flake_lock, &receipt.nix_input),
                archive_present: is_archive_present,
                evidence_files,
            })
        })
        .collect()
}

fn hash_file(path: &std::path::Path) -> Result<String, String> {
    let metadata = std::fs::metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if metadata.len() > MAX_EVIDENCE_FILE_BYTES {
        return Err(format!(
            "{} exceeds the archive evidence limit of {MAX_EVIDENCE_FILE_BYTES} bytes",
            path.display()
        ));
    }
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

fn distribution_observation(
    root: &std::path::Path,
    profile: &crate::declared::Profile,
) -> molten_core::release_dependency::DistributionObservation {
    let present_artifacts = profile
        .distribution
        .notice_artifacts
        .iter()
        .chain(profile.distribution.source_export_artifacts.iter())
        .filter(|relative_path| root.join(relative_path).is_file())
        .cloned()
        .collect();
    molten_core::release_dependency::DistributionObservation { present_artifacts }
}

#[cfg(test)]
mod tests;
