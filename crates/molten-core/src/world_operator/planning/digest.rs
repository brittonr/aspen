//! Canonical `blake3:` content-reference validation helpers for world operator workflow planning.

use super::super::*;

const BLAKE3_REFERENCE_PREFIX: &str = "blake3:";
const BLAKE3_HEX_DIGITS: usize = 64;

#[cfg_attr(
    molten_nightly,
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

fn is_content_ref(value: &str) -> bool {
    let Some(digest) = value.strip_prefix(BLAKE3_REFERENCE_PREFIX) else {
        return false;
    };
    digest.len() == BLAKE3_HEX_DIGITS && digest.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}
