//! The shared service-state assertion vocabulary.
//!
//! The lifecycle state machine stays the transition authority. These assertions are a projection
//! of committed state over one mapping table: `ready` implies `started`, `complete` reports a
//! normal one-shot finish, `failed` reports a failure, and a user-defined value satisfies no
//! requirement that names a built-in state. The projection never drives a transition and grants
//! no authority.

use super::table::*;
use crate::denial::*;
use crate::phases::values::*;
use crate::phases::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const MAX_SERVICE_ASSERTIONS: usize = 32;
const MAX_USER_DEFINED_BYTES: usize = 128;
const BUILT_IN_ASSERTION_COUNT: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ServiceStateAssertion {
    Started,
    Ready,
    Complete,
    Failed,
    UserDefined(String),
}

impl ServiceStateAssertion {
    pub fn as_str(&self) -> String {
        match self {
            Self::Started => "started".to_string(),
            Self::Ready => "ready".to_string(),
            Self::Complete => "complete".to_string(),
            Self::Failed => "failed".to_string(),
            Self::UserDefined(value) => value.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ServiceRequirement {
    Ready,
    Complete,
    Up,
}

impl ServiceRequirement {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Complete => "complete",
            Self::Up => "up",
        }
    }

    pub fn satisfied_by(self, assertions: &ServiceAssertionSet) -> bool {
        match self {
            Self::Ready => assertions.contains_ready(),
            Self::Complete => assertions.contains_complete(),
            Self::Up => assertions.is_up(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceAssertionSet {
    values: Vec<ServiceStateAssertion>,
}

impl ServiceAssertionSet {
    pub fn from_values(values: Vec<ServiceStateAssertion>) -> Result<Self> {
        if values.len() > MAX_SERVICE_ASSERTIONS {
            return Err(denial(format!("service assertion count {} exceeds {MAX_SERVICE_ASSERTIONS}", values.len())));
        }
        let mut ordered = values;
        ordered.sort();
        ordered.dedup();
        Ok(Self { values: ordered })
    }

    pub fn values(&self) -> &[ServiceStateAssertion] {
        &self.values
    }

    pub fn contains(&self, assertion: &ServiceStateAssertion) -> bool {
        self.values.contains(assertion)
    }

    pub fn contains_ready(&self) -> bool {
        self.values.contains(&ServiceStateAssertion::Ready)
    }

    pub fn contains_complete(&self) -> bool {
        self.values.contains(&ServiceStateAssertion::Complete)
    }

    pub fn is_up(&self) -> bool {
        self.contains_ready() || self.contains_complete()
    }

    pub fn contains_user_defined(&self, value: &str) -> bool {
        self.values
            .iter()
            .any(|assertion| matches!(assertion, ServiceStateAssertion::UserDefined(name) if name == value))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ServiceReadinessOutcome {
    Ready,
    Failed,
}

impl ServiceReadinessOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceAssertionInput<'a> {
    pub lifecycle_state: Option<State>,
    pub extension_phase: Option<&'a str>,
    pub readiness: Option<ServiceReadinessOutcome>,
    pub completed_normally: bool,
    pub user_defined: &'a [String],
}

/// The built-in assertions one or more mapping rows report.
#[derive(Debug, Clone, Copy, Default)]
struct BuiltIn {
    is_started: bool,
    is_ready: bool,
    is_failed: bool,
    is_complete: bool,
}

impl BuiltIn {
    fn of_row(row: &ServiceStateMappingRow, completed_normally: bool) -> Self {
        let is_ready = row.is_ready();
        Self {
            is_started: row.is_started() || is_ready,
            is_ready,
            is_failed: row.is_failed(),
            is_complete: row.is_normal_finish() && completed_normally,
        }
    }

    fn merge(self, other: Self) -> Self {
        Self {
            is_started: self.is_started || other.is_started,
            is_ready: self.is_ready || other.is_ready,
            is_failed: self.is_failed || other.is_failed,
            is_complete: self.is_complete || other.is_complete,
        }
    }

    fn values(self) -> Vec<ServiceStateAssertion> {
        let flagged = [
            (self.is_started || self.is_ready, ServiceStateAssertion::Started),
            (self.is_ready, ServiceStateAssertion::Ready),
            (self.is_complete, ServiceStateAssertion::Complete),
            (self.is_failed, ServiceStateAssertion::Failed),
        ];
        let mut values = Vec::with_capacity(BUILT_IN_ASSERTION_COUNT);
        values.extend(flagged.into_iter().filter(|(is_flagged, _)| *is_flagged).map(|(_, value)| value));
        values
    }
}

fn required_row(
    vocabulary: ServiceStateVocabulary,
    local_value: &str,
    unknown: &str,
) -> Result<&'static ServiceStateMappingRow> {
    mapping_row(vocabulary, local_value).ok_or_else(|| denial(format!("unknown {unknown} {local_value}")))
}

/// The mapping rows of the input's lifecycle state, extension phase and readiness outcome, in that
/// order; an unknown local value denies.
fn projected_rows(input: &ServiceAssertionInput<'_>) -> Result<Vec<&'static ServiceStateMappingRow>> {
    let lookups = [
        input
            .lifecycle_state
            .map(|state| (ServiceStateVocabulary::Lifecycle, state.as_str(), "lifecycle state")),
        input
            .extension_phase
            .map(|phase| (ServiceStateVocabulary::Extension, phase, "system-extension phase")),
        input
            .readiness
            .map(|outcome| (ServiceStateVocabulary::Readiness, outcome.as_str(), "readiness outcome")),
    ];
    lookups
        .into_iter()
        .flatten()
        .map(|(vocabulary, local_value, unknown)| required_row(vocabulary, local_value, unknown))
        .collect()
}

fn user_defined_value(value: &str) -> Result<ServiceStateAssertion> {
    validate_non_empty(value, "user-defined service state")?;
    if value.len() > MAX_USER_DEFINED_BYTES {
        return Err(denial(format!("user-defined service state exceeds {MAX_USER_DEFINED_BYTES} bytes")));
    }
    Ok(ServiceStateAssertion::UserDefined(value.to_owned()))
}

/// Projects committed lifecycle, extension and readiness state, plus user-defined values, into
/// the shared assertion set.
// r[impl molten.runtime_spine.service_state_union]
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn project_service_assertions(input: &ServiceAssertionInput<'_>) -> Result<ServiceAssertionSet> {
    let built_in = projected_rows(input)?
        .into_iter()
        .map(|row| BuiltIn::of_row(row, input.completed_normally))
        .fold(BuiltIn::default(), BuiltIn::merge);
    let mut values = Vec::with_capacity(usize::saturating_add(BUILT_IN_ASSERTION_COUNT, input.user_defined.len()));
    values.extend(built_in.values());
    for value in input.user_defined {
        values.push(user_defined_value(value)?);
    }
    ServiceAssertionSet::from_values(values)
}

/// Project a production readiness or service-status state into the shared set.
///
/// A state outside the readiness vocabulary reports no built-in assertion, so it never satisfies
/// a dependency that names one.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn project_readiness_state(state: &str) -> Result<ServiceAssertionSet> {
    let built_in = mapping_row(ServiceStateVocabulary::Readiness, state)
        .map(|row| BuiltIn::of_row(row, false))
        .unwrap_or_default();
    ServiceAssertionSet::from_values(built_in.values())
}
