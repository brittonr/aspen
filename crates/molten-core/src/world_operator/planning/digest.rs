//! Canonical `blake3:` content-reference validation helpers for world operator workflow planning.

use super::super::*;

pub(super) fn validate_ref(value: &str, field: &'static str, issues: &mut Vec<OpsWorkflowIssue>) {
    if !is_content_ref(value) {
        issues.push(OpsWorkflowIssue::InvalidReference(field));
    }
}
