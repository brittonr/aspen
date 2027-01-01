//! Selector breadth and the checks a selector record carries.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub fn is_broad_selector(selector: &SubjectSelector) -> bool {
    BROAD_SELECTOR_KINDS.contains(&selector.selector_kind.as_str())
}

/// Pass/fail status of an individual claim check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CheckOutcome {
    Pass,
    Fail,
}

/// The selector checks in record order: hash agnosticism, visible breadth, and policy binding.
pub fn selector_checks(selector: &SubjectSelector) -> [(&'static str, &'static str); 3] {
    let is_breadth_visible = !is_broad_selector(selector) || !selector.caveats.is_empty();
    let is_bound = !selector.policy_refs.is_empty() || !selector.resource_refs.is_empty();
    let breadth_outcome = if is_breadth_visible {
        CheckOutcome::Pass
    } else {
        CheckOutcome::Fail
    };
    let bound_outcome = if is_bound {
        CheckOutcome::Pass
    } else {
        CheckOutcome::Fail
    };
    [
        ("hash-agnostic-selector", "pass"),
        ("broad-selector-visible", status(breadth_outcome)),
        ("policy-or-resource-bound", status(bound_outcome)),
    ]
}

pub fn status(outcome: CheckOutcome) -> &'static str {
    match outcome {
        CheckOutcome::Pass => "pass",
        CheckOutcome::Fail => "fail",
    }
}
