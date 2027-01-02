//! The versioned, extension-owned conflict-classifier contract.
//!
//! The contract is data, not code: an extension binds one classifier from the kernel's closed
//! vocabulary of pure classifiers to its exact application and command schemas. Classification
//! sees only canonical commands, so no engine, transport, log, clock, storage, or runtime handle
//! can reach it. A schema outside the bound cohort, an unresolved alias, range, predicate, or
//! precondition, and an over-bound in-flight set all fall back conservatively. An `Independent`
//! result only permits a fast attempt; it never grants a commit.

pub const CLASSIFIER_CONTRACT_VERSION: u32 = 1;

/// The closed vocabulary of pure classifiers. `PointKeyV1` is
/// [`crate::commute::classify_conflict`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ClassifierKind {
    PointKeyV1,
}

// r[impl molten.consensus.fast_path_acceleration.conflict_binding]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictClassifierContract {
    pub contract_ref: alloc::string::String,
    pub version: u32,
    pub owner_extension_ref: alloc::string::String,
    pub application_schema_ref: alloc::string::String,
    pub command_schema_ref: alloc::string::String,
    pub classifier: ClassifierKind,
}

/// A canonical command as the classifier sees it: schema-bound, with no engine context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundCommand {
    pub command_ref: alloc::string::String,
    pub application_schema_ref: alloc::string::String,
    pub command_schema_ref: alloc::string::String,
    pub shape: crate::commute::CommandShape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ClassifierContractIssue {
    EmptyField(&'static str),
    UnsupportedVersion,
}

impl core::fmt::Display for ClassifierContractIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EmptyField(field) => write!(formatter, "empty-field:{field}"),
            Self::UnsupportedVersion => formatter.write_str("unsupported-version"),
        }
    }
}

impl core::error::Error for ClassifierContractIssue {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FallbackCause {
    InvalidContract,
    SchemaDrift,
    UnresolvedShape,
    InflightBoundExceeded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum BoundDecision {
    Independent,
    Conflict,
    Fallback(FallbackCause),
}

// r[impl molten.consensus.fast_path_acceleration.conflict_binding]
pub fn validate_classifier_contract(contract: &ConflictClassifierContract) -> alloc::vec::Vec<ClassifierContractIssue> {
    let fields = [
        ("contract ref", contract.contract_ref.as_str()),
        ("owner extension ref", contract.owner_extension_ref.as_str()),
        ("application schema ref", contract.application_schema_ref.as_str()),
        ("command schema ref", contract.command_schema_ref.as_str()),
    ];
    let mut issues: alloc::vec::Vec<ClassifierContractIssue> = fields
        .iter()
        .filter(|(_, value)| value.trim().is_empty())
        .map(|(field, _)| ClassifierContractIssue::EmptyField(field))
        .collect();
    if contract.version != CLASSIFIER_CONTRACT_VERSION {
        issues.push(ClassifierContractIssue::UnsupportedVersion);
    }
    issues
}

/// Classify one command pair under the bound contract.
// r[impl molten.consensus.fast_path_acceleration.conflict_binding]
pub fn classify_bound(
    contract: &ConflictClassifierContract,
    left: &BoundCommand,
    right: &BoundCommand,
) -> BoundDecision {
    if let Some(cause) = contract_cause(contract).or_else(|| command_cause(contract, left)) {
        return BoundDecision::Fallback(cause);
    }
    if let Some(cause) = command_cause(contract, right) {
        return BoundDecision::Fallback(cause);
    }
    match contract.classifier {
        ClassifierKind::PointKeyV1 => point_key_decision(&left.shape, &right.shape),
    }
}

fn point_key_decision(left: &crate::commute::CommandShape, right: &crate::commute::CommandShape) -> BoundDecision {
    match crate::commute::classify_conflict(left, right) {
        crate::commute::ConflictDecision::Independent => BoundDecision::Independent,
        crate::commute::ConflictDecision::Conflict => BoundDecision::Conflict,
        crate::commute::ConflictDecision::ConservativeFallback => {
            BoundDecision::Fallback(FallbackCause::UnresolvedShape)
        }
    }
}

/// Classify a candidate against the in-flight set: any fallback wins, then any conflict. The
/// candidate alone must already be classifiable, so an empty in-flight set does not bypass the
/// schema and shape checks. More in-flight commands than `inflight_bound` fall back.
// r[impl molten.consensus.fast_path_acceleration.conflict_binding]
pub fn classify_inflight(
    contract: &ConflictClassifierContract,
    candidate: &BoundCommand,
    inflight: &[BoundCommand],
    inflight_bound: u32,
) -> BoundDecision {
    if usize::try_from(inflight_bound).is_ok_and(|bound| inflight.len() > bound) {
        return BoundDecision::Fallback(FallbackCause::InflightBoundExceeded);
    }
    if let Some(cause) = contract_cause(contract).or_else(|| command_cause(contract, candidate)) {
        return BoundDecision::Fallback(cause);
    }
    debug_assert_eq!(candidate.application_schema_ref, contract.application_schema_ref);
    debug_assert_eq!(candidate.command_schema_ref, contract.command_schema_ref);
    let decisions = inflight.iter().map(|other| classify_bound(contract, candidate, other));
    let mut is_conflicting = false;
    for decision in decisions {
        match decision {
            BoundDecision::Fallback(cause) => return BoundDecision::Fallback(cause),
            BoundDecision::Conflict => is_conflicting = true,
            BoundDecision::Independent => {}
        }
    }
    if is_conflicting {
        BoundDecision::Conflict
    } else {
        BoundDecision::Independent
    }
}

fn contract_cause(contract: &ConflictClassifierContract) -> Option<FallbackCause> {
    (!validate_classifier_contract(contract).is_empty()).then_some(FallbackCause::InvalidContract)
}

fn command_cause(contract: &ConflictClassifierContract, command: &BoundCommand) -> Option<FallbackCause> {
    let is_drifted = command.application_schema_ref != contract.application_schema_ref
        || command.command_schema_ref != contract.command_schema_ref;
    if is_drifted {
        return Some(FallbackCause::SchemaDrift);
    }
    let is_unresolved = matches!(
        command.shape,
        crate::commute::CommandShape::Range { .. }
            | crate::commute::CommandShape::Alias { .. }
            | crate::commute::CommandShape::Conditional { .. }
            | crate::commute::CommandShape::ResponseDependent { .. }
            | crate::commute::CommandShape::Unknown { .. }
    );
    is_unresolved.then_some(FallbackCause::UnresolvedShape)
}

mod suite {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ExpectedRelation {
        Independent,
        Conflict,
        Fallback,
    }

    /// One semantic fixture of the declared command domain.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ConflictFixture {
        pub name: alloc::string::String,
        pub left: BoundCommand,
        pub right: BoundCommand,
        pub expected: ExpectedRelation,
    }

    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    pub enum FixtureFinding {
        /// The classifier called a pair independent that the fixture says conflicts or must fall
        /// back: a false non-conflict, the safety-critical direction.
        UnsafeIndependence(alloc::string::String),
        /// The fixture claimed independence that the classifier refutes.
        RefutedIndependence(alloc::string::String),
        /// Conflict and fallback were swapped; both are safe, but the fixture does not match.
        RelationMismatch(alloc::string::String),
    }

    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub struct FixtureReport {
        pub findings: alloc::vec::Vec<FixtureFinding>,
        pub independent_cases: usize,
        pub conflict_cases: usize,
        pub fallback_cases: usize,
    }

    impl FixtureReport {
        /// Matching fixtures that exercise every relation of the domain.
        pub fn is_complete(&self) -> bool {
            self.findings.is_empty() && self.independent_cases > 0 && self.conflict_cases > 0 && self.fallback_cases > 0
        }
    }

    // r[impl molten.consensus.fast_path_acceleration.conflict_binding]
    pub fn verify_conflict_fixtures(
        contract: &ConflictClassifierContract,
        fixtures: &[ConflictFixture],
    ) -> FixtureReport {
        let mut findings: alloc::vec::Vec<FixtureFinding> = fixtures
            .iter()
            .filter_map(|fixture| fixture_finding(fixture, classify_bound(contract, &fixture.left, &fixture.right)))
            .collect();
        findings.sort();
        let count = |relation: ExpectedRelation| fixtures.iter().filter(|fixture| fixture.expected == relation).count();
        FixtureReport {
            findings,
            independent_cases: count(ExpectedRelation::Independent),
            conflict_cases: count(ExpectedRelation::Conflict),
            fallback_cases: count(ExpectedRelation::Fallback),
        }
    }

    fn fixture_finding(fixture: &ConflictFixture, observed: BoundDecision) -> Option<FixtureFinding> {
        let name = fixture.name.clone();
        match (fixture.expected, observed) {
            (ExpectedRelation::Independent, BoundDecision::Independent)
            | (ExpectedRelation::Conflict, BoundDecision::Conflict)
            | (ExpectedRelation::Fallback, BoundDecision::Fallback(_)) => None,
            (ExpectedRelation::Independent, _) => Some(FixtureFinding::RefutedIndependence(name)),
            (_, BoundDecision::Independent) => Some(FixtureFinding::UnsafeIndependence(name)),
            (ExpectedRelation::Conflict | ExpectedRelation::Fallback, _) => {
                Some(FixtureFinding::RelationMismatch(name))
            }
        }
    }
}

pub use self::suite::*;
