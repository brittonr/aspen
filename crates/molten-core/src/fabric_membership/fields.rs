use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_sorted_tokens(
    field: &'static str,
    values: &[String],
    issues: &mut impl VecSink<MembershipIssue>,
) {
    if values.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push_item(MembershipIssue::CollectionLimitExceeded(field));
    }
    if !strictly_ordered_by(values, String::as_str) {
        issues.push_item(MembershipIssue::DuplicateValue(field));
    }
    for value in values {
        validate_token(crate::shared::FieldTag(field), value, issues);
    }
}

pub(super) fn validate_token(field: crate::shared::FieldTag, value: &str, issues: &mut impl VecSink<MembershipIssue>) {
    if value.is_empty() {
        issues.push_item(MembershipIssue::EmptyField(field.0));
    } else if value.len() > MAX_MEMBERSHIP_TEXT_BYTES || !crate::fabric::valid_fabric_token(value) {
        issues.push_item(MembershipIssue::MalformedToken(field.0));
    }
}

pub(super) fn validate_ref(field: crate::shared::FieldTag, value: &str, issues: &mut impl VecSink<MembershipIssue>) {
    if !crate::fabric::valid_blake3_ref(value) {
        issues.push_item(MembershipIssue::MalformedRef(field.0));
    }
}

pub(super) fn strictly_ordered_by<T, F>(values: &[T], key: F) -> bool
where F: Fn(&T) -> &str {
    values.windows(ADJACENT_PAIR_WIDTH).all(|pair| key(&pair[0]) < key(&pair[1]))
}

pub(super) fn same_unique_values<'a>(
    left: impl Iterator<Item = &'a str>,
    right: impl Iterator<Item = &'a str>,
) -> bool {
    let left = left.collect::<alloc::collections::BTreeSet<_>>();
    let right = right.collect::<alloc::collections::BTreeSet<_>>();
    left == right
}
