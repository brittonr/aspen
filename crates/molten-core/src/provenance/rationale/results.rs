//! Explanation rows, report bindings, usage, outcomes, and evaluation requests.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// One explained diagnostic row with its occurrence-identified support.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Explanation {
    pub rule: ExplanationRule,
    pub subject: String,
    pub support: Vec<SupportRef>,
}

impl Explanation {
    pub const fn code(&self) -> DiagnosticCode {
        self.rule.code()
    }

    /// Deterministic display text; its byte length is what the output bound counts.
    pub fn render(&self) -> String {
        let support = self
            .support
            .iter()
            .map(|reference| match reference {
                SupportRef::Field {
                    relation,
                    occurrence,
                    field,
                    value,
                } => format!(
                    "{}#{occurrence}.{}={}",
                    relation.label(),
                    field.label(),
                    value.as_deref().unwrap_or("missing")
                ),
                SupportRef::Absent { relation, key } => format!("absent {}[{key}]", relation.label()),
            })
            .collect::<Vec<_>>()
            .join("; ");
        let rendered = format!("{} {} <- {support}\n", self.rule.id(), self.subject);
        debug_assert!(rendered.starts_with(self.rule.id()));
        debug_assert!(rendered.ends_with('\n'));
        rendered
    }
}

/// Exact inputs an explanation report is bound to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplanationBinding {
    pub snapshot_ref: String,
    pub rule_revision: String,
    pub collections: CollectionDeclaration,
    pub limits: ExplanationLimits,
}

impl ExplanationBinding {
    pub fn binding_ref(&self) -> String {
        fingerprint::binding_identity(self)
    }
}

/// Resources one completed evaluation used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExplanationUsage {
    pub facts: usize,
    pub steps: usize,
    pub depth: u8,
    pub output_bytes: usize,
}

/// Completed evaluation over one snapshot. Explanations are sorted and capped by the output bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplanationReport {
    pub binding: ExplanationBinding,
    /// The validator's decision for the same snapshot; the explanation adds no authority.
    pub validator_admits: bool,
    pub explanations: Vec<Explanation>,
    pub omitted_explanations: usize,
    pub usage: ExplanationUsage,
}

/// Input row bound the explanation projection cannot represent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedInput {
    RowBound {
        relation: FactRelation,
        observed: usize,
        maximum: usize,
    },
    Limits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplanationBudget {
    Facts,
    Steps,
    Depth,
}

/// Explicit result of one explanation evaluation.
///
/// Only `Completed` and `Truncated` carry a report; every other outcome is a
/// refusal and never yields a release pass.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ExplanationOutcome {
    Completed(ExplanationReport),
    /// Evaluation completed but the output bound omitted some explanations.
    Truncated(ExplanationReport),
    Unavailable {
        snapshot_ref: String,
        relation: FactRelation,
    },
    Incomplete {
        snapshot_ref: String,
        relation: FactRelation,
    },
    Unsupported {
        snapshot_ref: String,
        reason: UnsupportedInput,
    },
    BudgetExhausted {
        snapshot_ref: String,
        budget: ExplanationBudget,
        maximum: usize,
    },
}

impl ExplanationOutcome {
    pub const fn report(&self) -> Option<&ExplanationReport> {
        match self {
            Self::Completed(report) | Self::Truncated(report) => Some(report),
            Self::Unavailable { .. }
            | Self::Incomplete { .. }
            | Self::Unsupported { .. }
            | Self::BudgetExhausted { .. } => None,
        }
    }

    /// True only for a completed evaluation whose same-snapshot validator report admits the
    /// release.
    pub fn admits_release(&self) -> bool {
        self.report().is_some_and(|report| report.validator_admits)
    }
}

/// One evaluation request: the immutable snapshot, its declared collection states, and limits.
#[derive(Debug, Clone, Copy)]
pub struct ExplanationRequest<'a> {
    pub snapshot: &'a ReleaseDependencyInput,
    pub collections: CollectionDeclaration,
    pub limits: ExplanationLimits,
}
