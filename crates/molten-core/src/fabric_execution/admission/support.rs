#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_bound(
    field: &'static str,
    bound: crate::shared::U64Bound,
    issues: &mut Vec<super::RunnerIntakeIssue>,
) {
    let crate::shared::U64Bound { actual, maximum } = bound;
    if actual == 0 {
        issues.push(super::RunnerIntakeIssue::ZeroBound(field));
    } else if actual > maximum {
        issues.push(super::RunnerIntakeIssue::BoundExceeded { field, actual, maximum });
    }
}

pub(super) fn validate_token(field: crate::shared::FieldTag, value: &str, issues: &mut Vec<super::RunnerIntakeIssue>) {
    if value.is_empty() {
        issues.push(super::RunnerIntakeIssue::EmptyField(field.0));
    } else if !crate::fabric::valid_fabric_token(value) {
        issues.push(super::RunnerIntakeIssue::MalformedToken {
            field: field.0,
            value: value.to_string(),
        });
    }
}

pub(super) fn validate_ref(field: crate::shared::FieldTag, value: &str, issues: &mut Vec<super::RunnerIntakeIssue>) {
    if value.is_empty() {
        issues.push(super::RunnerIntakeIssue::EmptyField(field.0));
    } else if !crate::fabric::valid_blake3_ref(value) {
        issues.push(super::RunnerIntakeIssue::MalformedRef {
            field: field.0,
            value: value.to_string(),
        });
    }
}

pub(super) fn validate_refs(field: &'static str, values: &[String], issues: &mut Vec<super::RunnerIntakeIssue>) {
    for value in values {
        validate_ref(crate::shared::FieldTag(field), value, issues);
    }
}
