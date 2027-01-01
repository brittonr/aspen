//! Explanation rules, their shapes, and the five lock-drift field pairs.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Explanation rule. Each rule refines one validator diagnostic family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ExplanationRule {
    GitLockSourceCoordinate,
    GitLockRevision,
    RegistryLockPackageVersion,
    RegistryLockSourceCoordinate,
    RegistryLockChecksum,
    ArchiveObservationAbsent,
    ArchiveReportedAbsent,
}

impl ExplanationRule {
    pub const fn id(self) -> &'static str {
        match self {
            Self::GitLockSourceCoordinate => "release-dependency/lock-drift/git-source-coordinate",
            Self::GitLockRevision => "release-dependency/lock-drift/git-revision",
            Self::RegistryLockPackageVersion => "release-dependency/lock-drift/registry-package-version",
            Self::RegistryLockSourceCoordinate => "release-dependency/lock-drift/registry-source-coordinate",
            Self::RegistryLockChecksum => "release-dependency/lock-drift/registry-checksum",
            Self::ArchiveObservationAbsent => "release-dependency/missing-archive-receipt/observation-absent",
            Self::ArchiveReportedAbsent => "release-dependency/missing-archive-receipt/reported-absent",
        }
    }

    pub const fn code(self) -> DiagnosticCode {
        match self.shape() {
            RuleShape::Drift(_) => DiagnosticCode::LockDrift,
            RuleShape::ArchiveObservationAbsent | RuleShape::ArchiveReportedAbsent => {
                DiagnosticCode::MissingArchiveReceipt
            }
        }
    }

    /// Derivation depth: 1 for a direct field comparison, 2 for an absence over a completed
    /// relation.
    pub const fn depth(self) -> u8 {
        match self.shape() {
            RuleShape::ArchiveObservationAbsent => ABSENCE_RULE_DEPTH,
            RuleShape::Drift(_) | RuleShape::ArchiveReportedAbsent => FIELD_RULE_DEPTH,
        }
    }

    pub(super) const fn shape(self) -> RuleShape {
        match self {
            Self::GitLockSourceCoordinate => RuleShape::Drift(GIT_LOCK_SOURCE),
            Self::GitLockRevision => RuleShape::Drift(GIT_LOCK_REVISION),
            Self::RegistryLockPackageVersion => RuleShape::Drift(REGISTRY_LOCK_VERSION),
            Self::RegistryLockSourceCoordinate => RuleShape::Drift(REGISTRY_LOCK_SOURCE),
            Self::RegistryLockChecksum => RuleShape::Drift(REGISTRY_LOCK_CHECKSUM),
            Self::ArchiveObservationAbsent => RuleShape::ArchiveObservationAbsent,
            Self::ArchiveReportedAbsent => RuleShape::ArchiveReportedAbsent,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(super) enum RuleShape {
    Drift(DriftRule),
    ArchiveObservationAbsent,
    ArchiveReportedAbsent,
}

/// A drift rule fires when the effective observation field differs from, or lacks, the expected
/// field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DriftRule {
    pub(super) rule: ExplanationRule,
    pub(super) expected: (FactRelation, ExplainedField),
    pub(super) observed: (FactRelation, ExplainedField),
}

pub(super) const GIT_LOCK_SOURCE: DriftRule = DriftRule {
    rule: ExplanationRule::GitLockSourceCoordinate,
    expected: (FactRelation::DependencyExpectation, ExplainedField::SourceCoordinate),
    observed: (FactRelation::DependencyObservation, ExplainedField::LockSourceCoordinate),
};
pub(super) const GIT_LOCK_REVISION: DriftRule = DriftRule {
    rule: ExplanationRule::GitLockRevision,
    expected: (FactRelation::DependencyExpectation, ExplainedField::ImmutableRevision),
    observed: (FactRelation::DependencyObservation, ExplainedField::LockRevision),
};
pub(super) const REGISTRY_LOCK_VERSION: DriftRule = DriftRule {
    rule: ExplanationRule::RegistryLockPackageVersion,
    expected: (FactRelation::RegistryExpectation, ExplainedField::PackageVersion),
    observed: (FactRelation::RegistryObservation, ExplainedField::LockPackageVersion),
};
pub(super) const REGISTRY_LOCK_SOURCE: DriftRule = DriftRule {
    rule: ExplanationRule::RegistryLockSourceCoordinate,
    expected: (FactRelation::RegistryExpectation, ExplainedField::SourceCoordinate),
    observed: (FactRelation::RegistryObservation, ExplainedField::LockSourceCoordinate),
};
pub(super) const REGISTRY_LOCK_CHECKSUM: DriftRule = DriftRule {
    rule: ExplanationRule::RegistryLockChecksum,
    expected: (FactRelation::RegistryExpectation, ExplainedField::Checksum),
    observed: (FactRelation::RegistryObservation, ExplainedField::LockChecksum),
};
