//! Vocabulary enums and dependency/registry expectations and observations.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum SourceKind {
    Git,
    CratesIo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum TransportPolicy {
    Https,
    PrivateRadicle,
    SshPinnedWithNixArchive,
    CratesIo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ReleaseDisposition {
    Runtime,
    OptionalRuntime,
    Development,
}

/// Dependency-graph edge a registry pin is classified onto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum DependencyPlane {
    Implementation,
    Development,
}

/// Root-manifest table that declares a dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ManifestTable {
    Dependencies,
    DevDependencies,
    BuildDependencies,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyExpectation {
    pub manifest_dependency: String,
    pub package_name: String,
    pub package_version: String,
    pub source_kind: SourceKind,
    pub source_coordinate: String,
    pub immutable_revision: String,
    pub nix_input: String,
    pub transport_policy: TransportPolicy,
    pub disposition: ReleaseDisposition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyObservation {
    pub manifest_dependency: String,
    pub package_name: String,
    pub package_version: String,
    pub manifest_source_coordinate: Option<String>,
    pub manifest_revision: Option<String>,
    pub lock_source_coordinate: Option<String>,
    pub lock_revision: Option<String>,
    pub nix_input: String,
    pub nix_revision: Option<String>,
}

/// Reviewed crates.io pin: exact version, Cargo.lock checksum, and manifest plane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryDependencyExpectation {
    pub manifest_dependency: String,
    pub package_name: String,
    pub package_version: String,
    pub source_kind: SourceKind,
    pub source_coordinate: String,
    pub checksum: String,
    pub transport_policy: TransportPolicy,
    pub plane: DependencyPlane,
    pub disposition: ReleaseDisposition,
}

/// Root-manifest and Cargo.lock facts observed for one registry pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryDependencyObservation {
    pub manifest_dependency: String,
    pub manifest_table: Option<ManifestTable>,
    pub manifest_version_requirement: Option<String>,
    pub is_manifest_optional: bool,
    pub lock_package_version: Option<String>,
    pub lock_source_coordinate: Option<String>,
    pub lock_checksum: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPackageIdentity {
    pub package_name: String,
    pub package_version: String,
    pub source_coordinate: String,
    pub immutable_revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalValenceAuthority {
    pub source_coordinate: String,
    pub immutable_revision: String,
}
