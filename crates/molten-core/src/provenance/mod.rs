//! Pure release-dependency validator behind the public `release_dependency` path.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod custody;
mod ledger;
mod model;
mod policy;
mod registry;
mod sources;
#[cfg(test)]
mod tests;

// `explanation` republishes the internal `rationale` module.
mod rationale;
pub mod explanation {
    pub use super::rationale::*;
}

pub use self::model::ArchiveReceiptExpectation;
pub use self::model::ArchiveReceiptObservation;
pub use self::model::CanonicalValenceAuthority;
pub use self::model::DependencyExpectation;
pub use self::model::DependencyObservation;
pub use self::model::DependencyPlane;
pub use self::model::DiagnosticCode;
pub use self::model::DistributionObservation;
pub use self::model::DistributionProfile;
pub use self::model::EvidenceFileExpectation;
pub use self::model::EvidenceFileObservation;
pub use self::model::ManifestTable;
pub use self::model::RegistryDependencyExpectation;
pub use self::model::RegistryDependencyObservation;
pub use self::model::ReleaseDependencyDiagnostic;
pub use self::model::ReleaseDependencyInput;
pub use self::model::ReleaseDependencyReport;
pub use self::model::ReleaseDisposition;
pub use self::model::ResolvedPackageIdentity;
pub use self::model::SourceKind;
pub use self::model::TransportPolicy;
use crate::accumulate::VecSink;

const SHA1_HEX_LENGTH: usize = 40;
const BLAKE3_HEX_LENGTH: usize = 64;
const MAX_DEPENDENCY_ROWS: usize = 64;
const MAX_REGISTRY_ROWS: usize = 64;
const MAX_ARCHIVE_RECEIPTS: usize = 16;
const MAX_EVIDENCE_FILES_PER_RECEIPT: usize = 16;
const MAX_DISTRIBUTION_ARTIFACTS: usize = 64;
const REQUIRED_AGPL_LICENSE: &str = "AGPL-3.0-or-later";
const REQUIRED_CANONICAL_VALENCE_PACKAGE: &str = "valence-core";
const REQUIRED_HTTPS_PREFIX: &str = "https://";
const REQUIRED_RADICLE_PREFIX: &str = "rad://";
const REQUIRED_ARCHIVE_STATUS: &str = "archived";
const LEGAL_ADVICE_NON_CLAIM: &str = "not legal advice";
const UNIVERSAL_COMPLIANCE_NON_CLAIM: &str = "does not prove compliance in every jurisdiction";

/// One required field compared between an expectation and its observation.
struct FieldComparison<'a> {
    code: DiagnosticCode,
    subject: &'a str,
    field: &'a str,
    expected: &'a str,
    observed: Option<&'a str>,
}

// r[impl molten.project.reproducible_dependencies.contract]
// r[impl molten.project.reproducible_dependencies.drift_validation]
// r[impl molten.project.reproducible_dependencies.canonical_valence]
// r[impl molten.project.reproducible_dependencies.unique_valence_identity]
// r[impl molten.project.reproducible_dependencies.cross_repo_dependencies]
// r[impl molten.project.agpl_distribution_profile.contract]
pub fn validate_release_dependencies(input: &ReleaseDependencyInput) -> ReleaseDependencyReport {
    let mut diagnostics: Vec<ReleaseDependencyDiagnostic> = Vec::new();
    sources::validate_bounds(input, &mut diagnostics);
    sources::validate_dependency_rows(input, &mut diagnostics);
    registry::validate_registry_rows(input, &mut diagnostics);
    policy::validate_resolved_package_identities(input, &mut diagnostics);
    policy::validate_unprofiled_dependencies(input, &mut diagnostics);
    policy::validate_canonical_valence(input, &mut diagnostics);
    custody::validate_archive_receipts(input, &mut diagnostics);
    policy::validate_distribution(input, &mut diagnostics);
    diagnostics.sort();
    diagnostics.dedup();
    let canonical_material = ledger::canonical_report_material(input, &diagnostics);
    ReleaseDependencyReport {
        diagnostics,
        canonical_material,
    }
}

fn compare_required(comparison: FieldComparison<'_>, diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>) {
    let FieldComparison {
        code,
        subject,
        field,
        expected,
        observed,
    } = comparison;
    let observed_fact = observed.map_or_else(|| "missing".to_string(), str::to_owned);
    let facts = vec![
        format!("expectation:{subject}:{field}={expected}"),
        format!("observation:{subject}:{field}={observed_fact}"),
    ];
    match observed {
        Some(actual) if actual == expected => {}
        Some(actual) => push_diagnostic_with_support(
            diagnostics,
            code,
            subject,
            format!("{field} mismatch: expected {expected}, observed {actual}"),
            facts,
        ),
        None => push_diagnostic_with_support(
            diagnostics,
            code,
            subject,
            format!("{field} is missing; expected {expected}"),
            facts,
        ),
    }
}

fn is_safe_relative_path(value: &str) -> bool {
    if value.is_empty() || value.starts_with('/') || value.contains('\\') {
        return false;
    }
    value.split('/').all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// Returns `true` when `value` is a canonical 40-character lowercase hexadecimal Git SHA-1
/// revision.
pub fn is_exact_revision(value: &str) -> bool {
    is_lowercase_hex_bytes(value.as_bytes(), SHA1_HEX_LENGTH)
}

fn is_lowercase_hex_bytes(bytes: &[u8], expected_len: usize) -> bool {
    bytes.len() == expected_len && bytes.iter().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn push_diagnostic(
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
    code: DiagnosticCode,
    subject: impl Into<String>,
    message: impl Into<String>,
) {
    push_diagnostic_with_support(diagnostics, code, subject, message, Vec::new());
}

fn push_diagnostic_with_support(
    diagnostics: &mut impl VecSink<ReleaseDependencyDiagnostic>,
    code: DiagnosticCode,
    subject: impl Into<String>,
    message: impl Into<String>,
    supporting_facts: Vec<String>,
) {
    diagnostics.push_item(ReleaseDependencyDiagnostic {
        code,
        subject: subject.into(),
        message: message.into(),
        rule_id: diagnostic_rule_id(code).to_string(),
        supporting_facts,
    });
}

fn diagnostic_rule_id(code: DiagnosticCode) -> &'static str {
    match code {
        DiagnosticCode::BoundExceeded => "release-dependency/bound-exceeded",
        DiagnosticCode::DuplicateDependency => "release-dependency/duplicate-dependency",
        DiagnosticCode::DuplicatePackageIdentity => "release-dependency/duplicate-package-identity",
        DiagnosticCode::FloatingRevision => "release-dependency/floating-revision",
        DiagnosticCode::FloatingVersion => "release-dependency/floating-version",
        DiagnosticCode::InvalidArchiveReceipt => "release-dependency/invalid-archive-receipt",
        DiagnosticCode::InvalidDistributionProfile => "release-dependency/invalid-distribution-profile",
        DiagnosticCode::InvalidSourceRow => "release-dependency/invalid-source-row",
        DiagnosticCode::LockDrift => "release-dependency/lock-drift",
        DiagnosticCode::ManifestDrift => "release-dependency/manifest-drift",
        DiagnosticCode::MissingArchiveReceipt => "release-dependency/missing-archive-receipt",
        DiagnosticCode::MissingDistributionArtifact => "release-dependency/missing-distribution-artifact",
        DiagnosticCode::MissingSourceRow => "release-dependency/missing-source-row",
        DiagnosticCode::NixDrift => "release-dependency/nix-drift",
        DiagnosticCode::NonCanonicalValence => "release-dependency/non-canonical-valence",
        DiagnosticCode::PlaneDrift => "release-dependency/plane-drift",
        DiagnosticCode::UnprofiledGitDependency => "release-dependency/unprofiled-git-dependency",
    }
}
