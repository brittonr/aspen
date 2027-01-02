use super::*;

const REVISION: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
const CHECKSUM: &str = "c00d04008994fed635a52323bbe1dd8c0947292183585ddf8f1090615fafc3c6";

struct RegistryPackage<'a> {
    name: &'a str,
    version: &'a str,
}

fn registry_row(package: RegistryPackage<'_>) -> crate::declared::RegistryDependencyRow {
    crate::declared::RegistryDependencyRow {
        manifest_dependency: package.name.to_owned(),
        package_name: package.name.to_owned(),
        package_version: package.version.to_owned(),
        source_kind: "crates-io".to_owned(),
        source_coordinate: CRATES_IO.to_owned(),
        checksum: CHECKSUM.to_owned(),
        transport_policy: "crates.io".to_owned(),
        plane: "implementation".to_owned(),
        disposition: "optional-runtime".to_owned(),
    }
}

#[test]
fn registry_observation_reads_table_and_string_requirements_with_lock_identity() {
    let manifest: toml::Value = toml::from_str(
        r#"
        [dependencies]
        marble = { version = "=16.0.2", optional = true }
        [dev-dependencies]
        art = "=1.0.0"
        "#,
    )
    .expect("manifest parses");
    let lock: toml::Value = toml::from_str(&format!(
        r#"
        [[package]]
        name = "marble"
        version = "15.0.0"
        source = "{CRATES_IO}"
        checksum = "{REVISION}"
        [[package]]
        name = "marble"
        version = "16.0.2"
        source = "{CRATES_IO}"
        checksum = "{CHECKSUM}"
        "#
    ))
    .expect("lock parses");

    let marble = registry_dependency_observation(
        &registry_row(RegistryPackage {
            name: "marble",
            version: "16.0.2",
        }),
        &manifest,
        &lock,
    );
    assert_eq!(marble.manifest_table, Some(molten_core::release_dependency::ManifestTable::Dependencies));
    assert_eq!(marble.manifest_version_requirement.as_deref(), Some("=16.0.2"));
    assert!(marble.is_manifest_optional);
    assert_eq!(marble.lock_package_version.as_deref(), Some("16.0.2"));
    assert_eq!(marble.lock_source_coordinate.as_deref(), Some(CRATES_IO));
    assert_eq!(marble.lock_checksum.as_deref(), Some(CHECKSUM));

    let art = registry_dependency_observation(
        &registry_row(RegistryPackage {
            name: "art",
            version: "1.0.0",
        }),
        &manifest,
        &lock,
    );
    assert_eq!(art.manifest_table, Some(molten_core::release_dependency::ManifestTable::DevDependencies));
    assert_eq!(art.manifest_version_requirement.as_deref(), Some("=1.0.0"));
    assert!(!art.is_manifest_optional);
    assert_eq!(art.lock_checksum, None);
}

#[test]
fn git_source_parser_accepts_exact_https_source() {
    let source = format!("git+https://github.com/example/repo.git?rev={REVISION}#{REVISION}");
    let parsed = parse_git_source(&source).expect("exact source parses");
    assert_eq!(parsed.0, "https://github.com/example/repo.git");
    assert_eq!(parsed.1, REVISION);
}

#[test]
fn git_source_parser_rejects_registry_and_missing_revision() {
    assert!(parse_git_source("registry+https://github.com/rust-lang/crates.io-index").is_none());
    assert!(parse_git_source("git+https://github.com/example/repo.git").is_none());
}
