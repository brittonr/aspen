//! Public input, diagnostic, and report types of the release-dependency validator.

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceFileExpectation {
    pub relative_path: String,
    pub blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveReceiptExpectation {
    pub id: String,
    pub source_coordinate: String,
    pub source_revision: String,
    pub nix_input: String,
    pub archive_path: String,
    pub status: String,
    pub evidence_files: Vec<EvidenceFileExpectation>,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceFileObservation {
    pub relative_path: String,
    pub blake3: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveReceiptObservation {
    pub id: String,
    pub nix_revision: Option<String>,
    pub archive_present: bool,
    pub evidence_files: Vec<EvidenceFileObservation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistributionProfile {
    pub license: String,
    pub source_coordinate: String,
    pub source_revision: String,
    pub notice_artifacts: Vec<String>,
    pub source_export_artifacts: Vec<String>,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistributionObservation {
    pub present_artifacts: alloc::collections::BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseDependencyInput {
    pub dependencies: Vec<DependencyExpectation>,
    pub observations: Vec<DependencyObservation>,
    pub registry_dependencies: Vec<RegistryDependencyExpectation>,
    pub registry_observations: Vec<RegistryDependencyObservation>,
    pub resolved_package_identities: Vec<ResolvedPackageIdentity>,
    pub unprofiled_git_dependencies: Vec<String>,
    pub canonical_valence: CanonicalValenceAuthority,
    pub archive_receipts: Vec<ArchiveReceiptExpectation>,
    pub archive_observations: Vec<ArchiveReceiptObservation>,
    pub distribution: DistributionProfile,
    pub distribution_observation: DistributionObservation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum DiagnosticCode {
    BoundExceeded,
    DuplicateDependency,
    DuplicatePackageIdentity,
    FloatingRevision,
    FloatingVersion,
    InvalidArchiveReceipt,
    InvalidDistributionProfile,
    InvalidSourceRow,
    LockDrift,
    ManifestDrift,
    MissingArchiveReceipt,
    MissingDistributionArtifact,
    MissingSourceRow,
    NixDrift,
    NonCanonicalValence,
    PlaneDrift,
    UnprofiledGitDependency,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReleaseDependencyDiagnostic {
    pub code: DiagnosticCode,
    pub subject: String,
    pub message: String,
    /// Stable explanation rule identity. It does not change admission behavior.
    pub rule_id: String,
    /// Bounded fact references that support the explanation, never new authority.
    pub supporting_facts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseDependencyReport {
    pub diagnostics: Vec<ReleaseDependencyDiagnostic>,
    pub canonical_material: String,
}

impl ReleaseDependencyReport {
    pub fn is_valid(&self) -> bool {
        self.diagnostics.is_empty()
    }
}
