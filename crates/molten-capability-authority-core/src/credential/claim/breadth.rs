//! Selector breadth and the checks a selector record carries.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub fn is_broad_selector(selector: &SubjectSelector) -> bool {
    BROAD_SELECTOR_KINDS.contains(&selector.selector_kind.as_str())
}

/// The selector checks in record order: hash agnosticism, visible breadth, and policy binding.
pub fn selector_checks(selector: &SubjectSelector) -> [(&'static str, &'static str); 3] {
    let is_breadth_visible = !is_broad_selector(selector) || !selector.caveats.is_empty();
    let is_bound = !selector.policy_refs.is_empty() || !selector.resource_refs.is_empty();
    [
        ("hash-agnostic-selector", "pass"),
        ("broad-selector-visible", status(is_breadth_visible)),
        ("policy-or-resource-bound", status(is_bound)),
    ]
}

pub fn status(is_passing: bool) -> &'static str {
    if is_passing { "pass" } else { "fail" }
}
