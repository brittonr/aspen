//! Status-subresource isolation for status operations.

/// Validate that a status operation only changes permitted fields.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusOperationInput {
    pub current_generation: u64,
    pub proposed_generation: u64,
    pub changes_desired_ref: bool,
    pub changes_desired_generation: bool,
    pub changes_finalizers: bool,
    pub changes_authority_metadata: bool,
    pub has_status_condition_evidence: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusOperationDecision {
    pub pass: bool,
    pub diagnostics: Vec<String>,
}

/// Validate that a status operation respects status subresource isolation.
///
/// A status operation may update observed-state refs and status conditions
/// for an observed generation, but MUST NOT advance desired generation,
/// change desired-state refs, alter finalizers, or alter authority-bearing
/// metadata.
pub fn validate_status_operation(input: &StatusOperationInput) -> StatusOperationDecision {
    let is_advancing_generation =
        input.changes_desired_generation && input.proposed_generation != input.current_generation;
    let violations = [
        (input.changes_desired_ref, "status operation cannot change desired-state ref"),
        (is_advancing_generation, "status operation cannot advance desired generation"),
        (input.changes_finalizers, "status operation cannot alter finalizers"),
        (input.changes_authority_metadata, "status operation cannot alter authority-bearing metadata"),
        (!input.has_status_condition_evidence, "status operation must have condition evidence"),
    ];
    let diagnostics: Vec<String> = violations
        .iter()
        .filter(|(is_violated, _)| *is_violated)
        .map(|(_, diagnostic)| (*diagnostic).to_string())
        .collect();
    let is_pass = diagnostics.is_empty();
    debug_assert!(diagnostics.len() <= violations.len());
    debug_assert!(!is_pass || input.has_status_condition_evidence);
    StatusOperationDecision {
        pass: is_pass,
        diagnostics,
    }
}
