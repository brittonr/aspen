//! Snapshot-bound, bounded explanations for the selected release-dependency
//! diagnostic families, `LockDrift` and `MissingArchiveReceipt`.
//!
//! The explanation is a view over the same immutable [`ReleaseDependencyInput`]
//! the validator decides on. Every evaluation starts fresh from one snapshot and
//! binds its result to that snapshot's identity, the rule revision, the declared
//! collection states and the limits. It grants no authority: a refused or
//! incomplete evaluation carries no report, and a completed report only mirrors
//! [`validate_release_dependencies`] for the same snapshot.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod audit;
mod engine;
mod fingerprint;
mod grammar;
mod results;
mod scan;
#[cfg(test)]
mod trials;

pub use self::audit::ReferenceIssue;
pub use self::audit::verify_explanation_references;
pub use self::engine::explain_release_dependencies;
pub use self::grammar::ExplanationRule;
pub use self::results::Explanation;
pub use self::results::ExplanationBinding;
pub use self::results::ExplanationBudget;
pub use self::results::ExplanationOutcome;
pub use self::results::ExplanationReport;
pub use self::results::ExplanationRequest;
pub use self::results::ExplanationUsage;
pub use self::results::UnsupportedInput;
use super::*;

/// Revision of the explanation rules, bound into every explanation.
pub const EXPLANATION_RULE_REVISION: &str = "molten.release-dependency.explanation.v1";
/// Largest evaluation step budget a caller may request.
pub const MAX_EXPLANATION_STEPS: usize = 4_096;
/// Largest projected fact budget a caller may request.
pub const MAX_EXPLANATION_FACTS: usize = 512;
/// Deepest derivation a caller may request: a field fact, or an absence over a completed relation.
pub const MAX_EXPLANATION_DEPTH: u8 = 2;
/// Largest rendered explanation output a caller may request.
pub const MAX_EXPLANATION_OUTPUT_BYTES: usize = 32_768;

const FIELD_RULE_DEPTH: u8 = 1;
const ABSENCE_RULE_DEPTH: u8 = 2;
const REPORTED_ABSENT_VALUE: &str = "false";

/// Whether a shell finished collecting one observation relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum CollectionState {
    Completed,
    Incomplete,
    Unavailable,
}

/// Declared collection state of every observation relation the rules read.
///
/// Only a relation declared completed can support an absence check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollectionDeclaration {
    pub dependency_observations: CollectionState,
    pub registry_observations: CollectionState,
    pub archive_observations: CollectionState,
}

impl CollectionDeclaration {
    pub const COMPLETED: Self = Self {
        dependency_observations: CollectionState::Completed,
        registry_observations: CollectionState::Completed,
        archive_observations: CollectionState::Completed,
    };

    fn states(self) -> [(FactRelation, CollectionState); 3] {
        [
            (FactRelation::DependencyObservation, self.dependency_observations),
            (FactRelation::RegistryObservation, self.registry_observations),
            (FactRelation::ArchiveObservation, self.archive_observations),
        ]
    }
}

/// Bounds for one evaluation. Every field must be positive and within its `MAX_EXPLANATION_*` cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExplanationLimits {
    pub max_steps: usize,
    pub max_facts: usize,
    pub max_depth: u8,
    pub max_output_bytes: usize,
}

impl ExplanationLimits {
    pub const MAXIMUM: Self = Self {
        max_steps: MAX_EXPLANATION_STEPS,
        max_facts: MAX_EXPLANATION_FACTS,
        max_depth: MAX_EXPLANATION_DEPTH,
        max_output_bytes: MAX_EXPLANATION_OUTPUT_BYTES,
    };

    fn is_supported(self) -> bool {
        (1..=MAX_EXPLANATION_STEPS).contains(&self.max_steps)
            && (1..=MAX_EXPLANATION_FACTS).contains(&self.max_facts)
            && (1..=MAX_EXPLANATION_DEPTH).contains(&self.max_depth)
            && (1..=MAX_EXPLANATION_OUTPUT_BYTES).contains(&self.max_output_bytes)
    }
}

/// Input relation a fact reference points into. Occurrences index the snapshot's row vectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum FactRelation {
    DependencyExpectation,
    DependencyObservation,
    RegistryExpectation,
    RegistryObservation,
    ArchiveExpectation,
    ArchiveObservation,
}

impl FactRelation {
    pub const fn label(self) -> &'static str {
        match self {
            Self::DependencyExpectation => "dependency-expectation",
            Self::DependencyObservation => "dependency-observation",
            Self::RegistryExpectation => "registry-expectation",
            Self::RegistryObservation => "registry-observation",
            Self::ArchiveExpectation => "archive-expectation",
            Self::ArchiveObservation => "archive-observation",
        }
    }
}

/// Row field named by a fact reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ExplainedField {
    SourceCoordinate,
    ImmutableRevision,
    PackageVersion,
    Checksum,
    LockSourceCoordinate,
    LockRevision,
    LockPackageVersion,
    LockChecksum,
    ArchivePath,
    ArchivePresent,
}

impl ExplainedField {
    pub const fn label(self) -> &'static str {
        match self {
            Self::SourceCoordinate => "source_coordinate",
            Self::ImmutableRevision => "immutable_revision",
            Self::PackageVersion => "package_version",
            Self::Checksum => "checksum",
            Self::LockSourceCoordinate => "lock_source_coordinate",
            Self::LockRevision => "lock_revision",
            Self::LockPackageVersion => "lock_package_version",
            Self::LockChecksum => "lock_checksum",
            Self::ArchivePath => "archive_path",
            Self::ArchivePresent => "archive_present",
        }
    }
}

/// One supporting fact of an explanation, identified by snapshot occurrence.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum SupportRef {
    /// A field of one row occurrence. `None` records a present row whose field is missing.
    Field {
        relation: FactRelation,
        occurrence: usize,
        field: ExplainedField,
        value: Option<String>,
    },
    /// No row keyed by `key` exists in a relation declared completed.
    Absent { relation: FactRelation, key: String },
}
