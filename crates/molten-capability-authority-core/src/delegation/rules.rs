//! Authority vocabularies, field validation, and capability matching.

use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const IDENTITY_TYPES: &[&str] = &[
    "principal",
    "node",
    "actor",
    "service",
    "session",
    "artifact",
    "execution",
];
const REVOCATION_TARGETS: &[&str] = &[
    "key",
    "principal",
    "delegation",
    "capability",
    "live-ref",
    "handler-binding",
    "session",
    "artifact",
    "authority-context",
];
const WILDCARD: &str = "*";

pub fn validate_identity_type(identity_type: &str) -> Result<()> {
    require_member(identity_type, IDENTITY_TYPES, Vocabulary::AuthorityIdentityType)
}

pub fn validate_revocation_target(target_kind: &str) -> Result<()> {
    require_member(target_kind, REVOCATION_TARGETS, Vocabulary::AuthorityRevocationTarget)
}

pub fn validate_grant(capability: &Grant) -> Result<()> {
    validate_non_empty(&capability.capability, crate::wire::FieldLabel("authority capability"))?;
    validate_non_empty(&capability.scope, crate::wire::FieldLabel("authority capability scope"))?;
    validate_non_empty(&capability.attenuation, crate::wire::FieldLabel("authority capability attenuation"))
}

/// Requested capability, operation, and scope checked against a [`Grant`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestedGrantAction<'a> {
    pub capability: &'a str,
    pub operation: &'a str,
    pub scope: &'a str,
}

/// Requested capability and operation matched against a grant's capability name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestedGrantOp<'a> {
    pub capability: &'a str,
    pub operation: &'a str,
}

/// Denies a value that is empty or only whitespace.
pub fn validate_non_empty(value: &str, field: crate::wire::FieldLabel) -> Result<()> {
    if value.trim().is_empty() {
        return Err(KernelError::Empty { field: field.0 });
    }
    Ok(())
}

pub use crate::denial::expected::require_ref;
pub use crate::denial::expected::validate_refs;

/// Whether `capability` admits the requested capability and operation on the requested scope.
pub fn grant_allows_current_action(capability: &Grant, action: RequestedGrantAction<'_>) -> bool {
    grant_name_matches(&capability.capability, RequestedGrantOp {
        capability: action.capability,
        operation: action.operation,
    }) && (capability.scope == action.scope || capability.scope == WILDCARD)
        && attenuation_allows(&capability.attenuation)
}

/// A capability name matches the wildcard, the requested capability or operation, or the exact
/// `{capability}:{operation}` pair.
pub fn grant_name_matches(capability: &str, requested: RequestedGrantOp<'_>) -> bool {
    let is_operation_pair = capability
        .strip_prefix(requested.capability)
        .and_then(|rest| rest.strip_prefix(':'))
        .is_some_and(|operation| operation == requested.operation);
    capability == WILDCARD
        || capability == requested.capability
        || capability == requested.operation
        || is_operation_pair
}

pub fn attenuation_allows(attenuation: &str) -> bool {
    matches!(attenuation, "scoped" | "unattenuated" | WILDCARD)
}
