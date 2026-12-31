//! Canonical `blake3:` content-reference validation helpers for world operator workflow planning.

use super::super::*;

#[cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::borrowed_argument_types,
        reason = "the bounded validator appends typed issues to one preallocated local sink"
    )
)]
pub(super) fn validate_ref(value: &str, field: &'static str, issues: &mut Vec<WorldWorkflowIssue>) {
    if !is_content_ref(value) {
        issues.push(WorldWorkflowIssue::InvalidReference(field));
    }
}
