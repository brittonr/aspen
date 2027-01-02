//! Bounded finding classification and the integrity decision over the resulting findings.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Findings and issues accumulated while classifying one plan's scan, capped at the plan's bound.
pub(super) struct FindingLedger<'a> {
    plan: &'a IntegrityPlan,
    findings: Vec<IntegrityFinding>,
    issues: Vec<ObservabilityIssue>,
}

impl<'a> FindingLedger<'a> {
    pub(super) fn new(plan: &'a IntegrityPlan, issues: Vec<ObservabilityIssue>) -> Self {
        Self {
            plan,
            findings: Vec::new(),
            issues,
        }
    }

    pub(super) fn into_parts(self) -> (Vec<IntegrityFinding>, Vec<ObservabilityIssue>) {
        (self.findings, self.issues)
    }

    pub(super) fn classify(&mut self, target: &IntegrityTarget, observation: &ScanObservation) {
        if target.kind != observation.kind {
            self.push_classified(target, observation, FindingClass::Corrupt, RepairRecommendation::QuarantineCandidate);
            return;
        }
        match status_classification(observation.status) {
            Some((class, recommendation)) => self.push_classified(target, observation, class, recommendation),
            None => self.classify_present(target, observation),
        }
    }

    pub(super) fn push_missing(&mut self, target: &IntegrityTarget) {
        let finding = IntegrityFinding {
            schema: INTEGRITY_FINDING_SCHEMA.to_string(),
            finding_id: finding_id(self.findings.len(), FindingClass::Missing),
            item_ref: Some(target.item_ref.clone()),
            class: FindingClass::Missing,
            expected_ref: target.expected_content_ref.clone(),
            observed_ref: None,
            recommendation: RepairRecommendation::RestoreCandidate,
            grants_mutation_authority: false,
        };
        self.push(finding);
    }

    pub(super) fn push_unexpected(&mut self, observation: &ScanObservation) {
        let finding = IntegrityFinding {
            schema: INTEGRITY_FINDING_SCHEMA.to_string(),
            finding_id: finding_id(self.findings.len(), FindingClass::Unexpected),
            item_ref: Some(observation.item_ref.clone()),
            class: FindingClass::Unexpected,
            expected_ref: None,
            observed_ref: observation.observed_content_ref.clone(),
            recommendation: RepairRecommendation::OperatorReview,
            grants_mutation_authority: false,
        };
        self.push(finding);
    }

    pub(super) fn add_completion(&mut self, completion: &ScanCompletion) {
        let completion_class = if completion.cancelled {
            Some((FindingClass::Cancelled, RepairRecommendation::VerifyAgain))
        } else if completion.unavailable {
            Some((FindingClass::Unavailable, RepairRecommendation::OperatorReview))
        } else if !completion.exhausted || completion.scanned_items != completion.declared_items {
            Some((FindingClass::PartialScan, RepairRecommendation::VerifyAgain))
        } else {
            None
        };
        if let Some((class, recommendation)) = completion_class {
            let finding = IntegrityFinding {
                schema: INTEGRITY_FINDING_SCHEMA.to_string(),
                finding_id: finding_id(self.findings.len(), class),
                item_ref: None,
                class,
                expected_ref: None,
                observed_ref: None,
                recommendation,
                grants_mutation_authority: false,
            };
            self.push(finding);
        }
        debug_assert!(self.findings.len() <= self.plan.max_findings);
        debug_assert!(completion_class.is_none() || !self.findings.is_empty() || !self.issues.is_empty());
    }

    fn classify_present(&mut self, target: &IntegrityTarget, observation: &ScanObservation) {
        debug_assert_eq!(observation.status, ScanItemStatus::Present);
        if let Some(expected_ref) = target.expected_content_ref.as_deref()
            && observation.observed_content_ref.as_deref() != Some(expected_ref)
        {
            self.push_classified(
                target,
                observation,
                FindingClass::ContentMismatch,
                RepairRecommendation::QuarantineCandidate,
            );
        }
        if let Some(expected_length) = target.expected_length
            && observation.observed_length != Some(expected_length)
        {
            self.push_classified(
                target,
                observation,
                FindingClass::LengthMismatch,
                RepairRecommendation::RepairCandidate,
            );
        }
        debug_assert!(self.findings.len() <= self.plan.max_findings);
    }

    fn push_classified(
        &mut self,
        target: &IntegrityTarget,
        observation: &ScanObservation,
        class: FindingClass,
        recommendation: RepairRecommendation,
    ) {
        let finding = IntegrityFinding {
            schema: INTEGRITY_FINDING_SCHEMA.to_string(),
            finding_id: finding_id(self.findings.len(), class),
            item_ref: Some(target.item_ref.clone()),
            class,
            expected_ref: target.expected_content_ref.clone(),
            observed_ref: observation.observed_content_ref.clone(),
            recommendation,
            grants_mutation_authority: false,
        };
        self.push(finding);
    }

    fn push(&mut self, finding: IntegrityFinding) {
        if self.findings.len() >= self.plan.max_findings {
            if !self.issues.contains(&ObservabilityIssue::FindingLimitExceeded) {
                self.issues.push(ObservabilityIssue::FindingLimitExceeded);
            }
            return;
        }
        self.findings.push(finding);
    }
}

/// Maps a non-present scan status to its finding; a present item is compared against the target.
const fn status_classification(status: ScanItemStatus) -> Option<(FindingClass, RepairRecommendation)> {
    match status {
        ScanItemStatus::Present => None,
        ScanItemStatus::Missing => Some((FindingClass::Missing, RepairRecommendation::RestoreCandidate)),
        ScanItemStatus::Corrupt => Some((FindingClass::Corrupt, RepairRecommendation::QuarantineCandidate)),
        ScanItemStatus::PermissionDenied => {
            Some((FindingClass::PermissionDenied, RepairRecommendation::OperatorReview))
        }
        ScanItemStatus::Unsupported => Some((FindingClass::Unsupported, RepairRecommendation::OperatorReview)),
        ScanItemStatus::OverBound => Some((FindingClass::OverBound, RepairRecommendation::OperatorReview)),
        ScanItemStatus::Cancelled => Some((FindingClass::Cancelled, RepairRecommendation::VerifyAgain)),
    }
}

pub(super) fn integrity_decision(
    plan: &IntegrityPlan,
    completion: &ScanCompletion,
    findings: &[IntegrityFinding],
    issues: &[ObservabilityIssue],
    is_complete: bool,
) -> IntegrityDecision {
    if issues.iter().any(|issue| {
        matches!(
            issue,
            ObservabilityIssue::PlanNotReadOnly
                | ObservabilityIssue::MutationWithoutAuthority
                | ObservabilityIssue::ProfileMismatch
                | ObservabilityIssue::SchemaMismatch(_)
                | ObservabilityIssue::MalformedRef(_)
        )
    }) {
        return IntegrityDecision::Deny;
    }
    if completion.cancelled {
        return IntegrityDecision::Cancelled;
    }
    if completion.unavailable || issues.contains(&ObservabilityIssue::FindingLimitExceeded) {
        return IntegrityDecision::Unavailable;
    }
    if plan.require_complete && !is_complete {
        return IntegrityDecision::Partial;
    }
    debug_assert!(!completion.cancelled && !completion.unavailable);
    debug_assert!(!plan.require_complete || is_complete);
    if findings.is_empty() {
        IntegrityDecision::Pass
    } else {
        IntegrityDecision::Fail
    }
}

fn finding_id(index: usize, class: FindingClass) -> String {
    format!("finding-{index}-{}", class.as_str())
}
