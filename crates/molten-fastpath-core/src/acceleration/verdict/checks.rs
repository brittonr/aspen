//! The issue collectors of the acceleration production verdict, one family per function.

type Issue = super::ProductionIssue;
type Class = super::ProductionEvidenceClass;
type Request<'a> = super::ProductionRequest<'a>;
type Input<'a> = super::ProductionInput<'a>;

const ADJACENT_PAIR: usize = 2;

fn environment<'a>(request: &Request<'a>) -> &'a str {
    &request.descriptor.environment.environment_ref
}

pub(super) fn scope_issues(request: &Request<'_>) -> impl Iterator<Item = Issue> {
    let environment = environment(request);
    let is_undeclared = environment.trim().is_empty() || environment == super::LOOPBACK_EXPERIMENTAL_ENVIRONMENT;
    let is_production = request.descriptor.environment.selection == crate::envelope::SelectionMode::Production;
    [
        (!is_production).then_some(Issue::NotProductionSelection),
        is_undeclared.then_some(Issue::UndeclaredEnvironment),
        request.descriptor_ref.trim().is_empty().then_some(Issue::EmptyDescriptorRef),
    ]
    .into_iter()
    .flatten()
}

/// Every class needs a non-empty ref; the classes the descriptor itself binds must name the same
/// ref the descriptor does.
pub(super) fn evidence_issues(
    request: &Request<'_>,
    evidence: Option<&super::ProductionEvidence>,
) -> alloc::vec::Vec<Issue> {
    let Some(evidence) = evidence else {
        return alloc::vec![Issue::EvidenceMissing];
    };
    let declared = &request.descriptor.evidence;
    let bound = [
        (Class::HazardModel, Some(declared.model_run_ref.as_str())),
        (Class::Simulation, declared.simulation_ref.as_deref()),
        (Class::ConflictDomain, Some(declared.conflict_fixtures_ref.as_str())),
    ];
    let incomplete = super::required_production_evidence()
        .iter()
        .filter(|class| evidence.refs.get(*class).is_none_or(|value| value.trim().is_empty()))
        .map(|class| Issue::EvidenceIncomplete(*class));
    let mismatched = bound
        .into_iter()
        .filter(|(class, expected)| evidence.refs.get(class).is_some_and(|value| Some(value.as_str()) != *expected))
        .map(|(class, _)| Issue::EvidenceMismatch(class));
    let scalar = [
        (evidence.environment_ref != environment(request)).then_some(Issue::EvidenceOutOfScope),
        evidence.failure_model_ref.trim().is_empty().then_some(Issue::FailureModelUndeclared),
    ];
    debug_assert!(!super::required_production_evidence().is_empty());
    debug_assert_eq!(scalar[0].is_some(), evidence.environment_ref != environment(request));
    incomplete.chain(mismatched).chain(scalar.into_iter().flatten()).collect()
}

pub(super) fn benchmark_issues(
    request: &Request<'_>,
    verdict: Option<&super::BenchmarkDecision>,
) -> alloc::vec::Vec<Issue> {
    let Some(verdict) = verdict else {
        return alloc::vec![Issue::BenchmarkVerdictMissing];
    };
    let is_out_of_scope = verdict.verdict_ref.trim().is_empty()
        || verdict.thresholds_ref.trim().is_empty()
        || verdict.descriptor_ref != request.descriptor_ref
        || verdict.environment_ref != environment(request);
    let issues: alloc::vec::Vec<_> = [
        is_out_of_scope.then_some(Issue::BenchmarkOutOfScope),
        (verdict.non_regression != super::ThresholdOutcome::Met).then_some(Issue::BenchmarkRegression),
        (verdict.benefit != super::ThresholdOutcome::Met).then_some(Issue::BenchmarkNoBenefit),
        (verdict.thresholds != crate::acceleration::ledger::ThresholdStatus::Accepted)
            .then_some(Issue::BenchmarkThresholdsUnaccepted),
        (verdict.environment == crate::acceleration::ledger::BenchmarkEnvironment::Loopback)
            .then_some(Issue::BenchmarkLoopback),
    ]
    .into_iter()
    .flatten()
    .collect();
    debug_assert!(issues.len() <= 5);
    debug_assert_eq!(
        verdict.non_regression != super::ThresholdOutcome::Met,
        issues.contains(&Issue::BenchmarkRegression)
    );
    issues
}

/// The rollback posture must be declared and be the descriptor's own.
pub(super) fn rollback_issue(request: &Request<'_>, rollback_ref: &str) -> Option<Issue> {
    if rollback_ref.trim().is_empty() {
        return Some(Issue::RollbackUndeclared);
    }
    (rollback_ref != request.descriptor.rollback_posture_ref).then_some(Issue::RollbackMismatch)
}

pub(super) fn approval_issues(input: &Input<'_>) -> alloc::vec::Vec<Issue> {
    let Some(approval) = input.approval else {
        return alloc::vec![Issue::ApprovalMissing];
    };
    let mut issues: alloc::vec::Vec<Issue> =
        is_malformed(approval).then_some(Issue::ApprovalMalformed).into_iter().collect();
    issues.extend(approval_mismatches(input, approval));
    issues.extend(window_issue(approval, input.request.evaluated_at));
    issues
}

fn is_malformed(approval: &super::OperatorApprovalReceipt) -> bool {
    let is_sorted_unique = approval.evidence_refs.windows(ADJACENT_PAIR).all(|pair| pair[0] < pair[1]);
    approval.approval_ref.trim().is_empty()
        || approval.operator_id.trim().is_empty()
        || approval.expires_at <= approval.approved_at
        || approval.evidence_refs.is_empty()
        || !is_sorted_unique
}

fn approval_mismatches<'a>(
    input: &'a Input<'_>,
    approval: &'a super::OperatorApprovalReceipt,
) -> impl Iterator<Item = Issue> + 'a {
    let thresholds = input.benchmark_verdict.map(|verdict| verdict.thresholds_ref.as_str());
    let failure_model = input.evidence.map(|evidence| evidence.failure_model_ref.as_str());
    [
        (thresholds != Some(approval.policy_ref.as_str()), super::ApprovalSubject::Thresholds),
        (approval.descriptor_ref != input.request.descriptor_ref, super::ApprovalSubject::Descriptor),
        (approval.environment != environment(&input.request), super::ApprovalSubject::Environment),
        (failure_model != Some(approval.failure_model_ref.as_str()), super::ApprovalSubject::FailureModel),
        (!reviews_every_bound_ref(input, approval), super::ApprovalSubject::ReviewedRefs),
    ]
    .into_iter()
    .filter(|(is_mismatch, _)| *is_mismatch)
    .map(|(_, subject)| Issue::ApprovalMismatch(subject))
}

/// The approval reviews exactly the evidence, benchmark verdict, base decision, and rollback refs
/// presented, no more and no fewer.
fn reviews_every_bound_ref(input: &Input<'_>, approval: &super::OperatorApprovalReceipt) -> bool {
    let evidence = input
        .evidence
        .into_iter()
        .flat_map(|evidence| evidence.refs.values().map(alloc::string::String::as_str));
    let verdict = input.benchmark_verdict.map(|verdict| verdict.verdict_ref.as_str());
    let base = match input.base_receipt {
        crate::acceleration::warrant::BaseProductionAdmission::Receipted(receipt) => {
            Some(receipt.decision_ref.as_str())
        }
        crate::acceleration::warrant::BaseProductionAdmission::Denied(_) => None,
    };
    let bound = evidence
        .chain(verdict)
        .chain(base)
        .chain(core::iter::once(input.rollback_ref))
        .collect::<alloc::collections::BTreeSet<_>>();
    let reviewed = approval
        .evidence_refs
        .iter()
        .map(alloc::string::String::as_str)
        .collect::<alloc::collections::BTreeSet<_>>();
    debug_assert!(!bound.is_empty());
    debug_assert!(bound.contains(input.rollback_ref));
    bound == reviewed
}

fn window_issue(approval: &super::OperatorApprovalReceipt, evaluated_at: Option<u64>) -> Option<Issue> {
    let Some(now) = evaluated_at else {
        return Some(Issue::EvaluationTimeMissing);
    };
    if approval.expires_at.saturating_sub(approval.approved_at) > super::MAX_APPROVAL_SECONDS {
        return Some(Issue::ApprovalWindowExceeded);
    }
    if now < approval.approved_at {
        return Some(Issue::ApprovalNotYetValid);
    }
    (now >= approval.expires_at).then_some(Issue::ApprovalExpired)
}
