//! Test-only explanation trials: the fixture corpus, outcome and reference cases, and the
//! comparison with a minimal relational pilot (issue #11).

#![cfg(test)]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod comparison;
mod fixtures;
mod grounding;
mod refusals;
mod relational;

use super::*;

fn request(snapshot: &ReleaseDependencyInput) -> ExplanationRequest<'_> {
    ExplanationRequest {
        snapshot,
        collections: CollectionDeclaration::COMPLETED,
        limits: ExplanationLimits::MAXIMUM,
    }
}

fn completed(snapshot: &ReleaseDependencyInput) -> ExplanationReport {
    match explain_release_dependencies(&request(snapshot)) {
        ExplanationOutcome::Completed(report) => report,
        other => panic!("expected a completed explanation, got {other:?}"),
    }
}

fn with_limits(snapshot: &ReleaseDependencyInput, limits: ExplanationLimits) -> ExplanationOutcome {
    explain_release_dependencies(&ExplanationRequest {
        limits,
        ..request(snapshot)
    })
}

fn has_code(snapshot: &ReleaseDependencyInput, code: DiagnosticCode, subject: &str) -> bool {
    validate_release_dependencies(snapshot)
        .diagnostics
        .iter()
        .any(|row| row.code == code && row.subject == subject)
}

fn explanation(report: &ExplanationReport, rule: ExplanationRule, subject: &str) -> Explanation {
    report
        .explanations
        .iter()
        .find(|row| row.rule == rule && row.subject == subject)
        .cloned()
        .unwrap_or_else(|| panic!("missing {rule:?} for {subject}"))
}
