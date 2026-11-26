//! Authority vocabularies, field validation, and capability matching.

use super::types::Capability;
use crate::error::AuthorityError;
use crate::error::RefContext;
use crate::error::Result;
use crate::error::Vocabulary;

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

fn require_member(value: &str, members: &[&str], vocabulary: Vocabulary) -> Result<()> {
    if members.contains(&value) {
        return Ok(());
    }
    Err(AuthorityError::Unsupported {
        vocabulary,
        value: String::from(value),
    })
}

pub fn validate_capability(capability: &Capability) -> Result<()> {
    validate_non_empty(&capability.capability, "authority capability")?;
    validate_non_empty(&capability.scope, "authority capability scope")?;
    validate_non_empty(&capability.attenuation, "authority capability attenuation")
}

/// Denies a value that is empty or only whitespace.
pub fn validate_non_empty(value: &str, field: &'static str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(AuthorityError::Empty { field });
    }
    Ok(())
}

/// Checks that `reference` is a canonical content reference for `field`.
pub fn require_ref(reference: &str, field: &'static str) -> Result<()> {
    crate::error::require_ref(reference, RefContext::Expected(field))
}

pub fn validate_refs(refs: &[String], field: &'static str) -> Result<()> {
    crate::error::require_refs(refs.iter().map(String::as_str), RefContext::Expected(field))
}

/// Whether `capability` admits the requested capability and operation on the requested scope.
pub fn capability_allows_current_action(
    capability: &Capability,
    requested_capability: &str,
    requested_operation: &str,
    requested_scope: &str,
) -> bool {
    capability_name_matches(&capability.capability, requested_capability, requested_operation)
        && (capability.scope == requested_scope || capability.scope == WILDCARD)
        && attenuation_allows(&capability.attenuation)
}

/// A capability name matches the wildcard, the requested capability or operation, or the exact
/// `{capability}:{operation}` pair.
pub fn capability_name_matches(capability: &str, requested_capability: &str, requested_operation: &str) -> bool {
    let is_operation_pair = capability
        .strip_prefix(requested_capability)
        .and_then(|rest| rest.strip_prefix(':'))
        .is_some_and(|operation| operation == requested_operation);
    capability == WILDCARD
        || capability == requested_capability
        || capability == requested_operation
        || is_operation_pair
}

pub fn attenuation_allows(attenuation: &str) -> bool {
    matches!(attenuation, "scoped" | "unattenuated" | WILDCARD)
}
