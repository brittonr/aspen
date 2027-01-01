//! The recovery-before-new-view gate, the specification scenarios, report validation, and the
//! mutants that must fail: reordered recovery, a missing or false marker, and early new-view work.

type Operation = crate::quorate::OperationIdentity;

type Gate = crate::acceleration::recover::RecoveryGate;
type Issue = crate::succession::RecoveryIssue;
type Plan = crate::acceleration::recover::RecoveryPlan;
type Report = crate::acceleration::recover::RecoveryReport;

const THREE: usize = crate::tests::support::THREE_NODES;
const LATER_VIEW: u64 = crate::tests::support::NEXT_VIEW + 1;

fn op(index: usize) -> Operation {
    super::commands(super::COMMANDS.len())[index].clone()
}

fn reports_in(view: u64, logs: &[(usize, Vec<Operation>)]) -> Vec<Report> {
    logs.iter()
        .map(|(index, accepted)| Report {
            replica_id: crate::tests::support::replica(*index),
            base_view: view,
            accepted: accepted.clone(),
        })
        .collect()
}

fn evidence<'a>(
    reports: &'a [Report],
    base_log: &'a [Operation],
    quorums: &'a crate::acceleration::recover::RecoveryQuorums,
) -> crate::acceleration::recover::RecoveryEvidence<'a> {
    crate::acceleration::recover::RecoveryEvidence {
        reports,
        base_log,
        quorums,
    }
}

fn plan(reports: &[Report], base_log: &[Operation]) -> Plan {
    crate::acceleration::recover::plan_recovery(reports, base_log, &super::quorums(THREE)).expect("plan")
}

/// A gate paused for the next view after fast-committing `fast` in the initial view.
fn paused(fast: &[Operation]) -> Gate {
    let mut gate = Gate::new(crate::tests::support::INITIAL_VIEW);
    for operation in fast {
        gate.record_fast_commit(operation).expect("fast commit in a normal view");
    }
    gate.begin_view_change(crate::tests::support::NEXT_VIEW).expect("pause");
    gate
}

/// The proposer fails after a client saw `a` fast-commit; the survivors recover it first.
// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn a_replied_fast_commit_is_recovered_before_new_view_work_is_admitted() {
    let reports = reports_in(crate::tests::support::NEXT_VIEW, &[(1, vec![op(0), op(1)]), (2, vec![op(0)])]);
    let quorums = super::quorums(THREE);
    let plan = plan(&reports, &[]);
    assert_eq!(plan.ordered, vec![op(0)], "`b` lacks the threshold");
    let mut gate = paused(&[op(0)]);
    assert!(!gate.admits_new_view_work());
    gate.agree(&plan, evidence(&reports, &[], &quorums)).expect("agree");
    assert_eq!(gate.next_recovery_append(), Some(&op(0)));
    assert_eq!(gate.observe_base_commit(&op(2)), Err(Issue::NewViewWorkBeforeResume));
    assert_eq!(gate.commit_marker(&plan.marker), Err(Issue::MarkerBeforeRecoveredWork));
    gate.observe_base_commit(&op(0)).expect("recovered command commits first");
    assert_eq!(gate.resume(crate::tests::support::NEXT_VIEW), Err(Issue::ResumeBeforeMarker));
    assert_eq!(gate.pending_marker(), Some(plan.marker));
    gate.commit_marker(&plan.marker).expect("marker");
    assert!(!gate.admits_new_view_work(), "the marker alone does not resume the view");
    assert_eq!(gate.observe_base_commit(&op(2)), Err(Issue::NewViewWorkBeforeResume));
    gate.resume(crate::tests::support::NEXT_VIEW).expect("resume");
    assert!(gate.admits_new_view_work());
    gate.observe_base_commit(&op(2)).expect("new-view work after resume");
}

/// Recovery agrees `[a, b]`, commits `a`, and another view begins before the marker.
// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn an_interrupted_recovery_carries_its_order_forward_and_stays_closed() {
    let quorums = super::quorums(THREE);
    let first = reports_in(crate::tests::support::NEXT_VIEW, &[(0, vec![op(0), op(1)]), (1, vec![op(0), op(1)])]);
    let mut gate = paused(&[]);
    gate.agree(&plan(&first, &[]), evidence(&first, &[], &quorums)).expect("agree");
    gate.observe_base_commit(&op(0)).expect("commit a");
    gate.begin_view_change(LATER_VIEW).expect("interrupt");
    assert!(!gate.admits_new_view_work());
    assert_eq!(gate.recovered(), [op(0), op(1)]);
    assert_eq!(gate.record_fast_commit(&op(2)), Err(Issue::FastCommitOutsideNormalView));
    let base = [op(0)];
    let dropping = reports_in(LATER_VIEW, &[(1, vec![op(0), op(1)]), (2, vec![op(0)])]);
    let shorter = plan(&dropping, &base);
    assert!(shorter.ordered.is_empty(), "this quorum alone would not recover `b`");
    let carried = gate.agree(&shorter, evidence(&dropping, &base, &quorums));
    assert_eq!(carried, Err(Issue::RecoverySetDropsAcceptedCommand));
    let keeping = reports_in(LATER_VIEW, &[(0, vec![op(0), op(1)]), (1, vec![op(0), op(1)])]);
    let next = plan(&keeping, &base);
    gate.agree(&next, evidence(&keeping, &base, &quorums)).expect("agree the carried order");
    gate.observe_base_commit(&op(1)).expect("commit b");
    gate.commit_marker(&next.marker).expect("marker");
    gate.resume(LATER_VIEW).expect("resume");
    assert!(gate.admits_new_view_work());
}

/// Mutants: a reordered plan, reordered commits, and a plan that drops a recorded fast commit.
// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn reordered_recovery_is_refused() {
    let quorums = super::quorums(THREE);
    let reports = reports_in(crate::tests::support::NEXT_VIEW, &[(0, vec![op(0), op(1)]), (1, vec![op(0), op(1)])]);
    let correct = plan(&reports, &[]);
    let mut reordered = correct.clone();
    reordered.ordered.reverse();
    let mut gate = paused(&[]);
    let refused = gate.agree(&reordered, evidence(&reports, &[], &quorums));
    assert_eq!(refused, Err(Issue::RecoveryOrderUnsupported));
    let mut truncated = correct.clone();
    truncated.ordered.pop();
    truncated.marker.sealed_commands -= 1;
    assert_eq!(gate.agree(&truncated, evidence(&reports, &[], &quorums)), Err(Issue::RecoveryIncomplete));
    gate.agree(&correct, evidence(&reports, &[], &quorums)).expect("agree");
    assert_eq!(gate.observe_base_commit(&op(1)), Err(Issue::RecoveredOutOfOrder));
    let mut forgetful = paused(&[op(2)]);
    let dropped = forgetful.agree(&correct, evidence(&reports, &[], &quorums));
    assert_eq!(dropped, Err(Issue::RecoverySetDropsAcceptedCommand));
}

/// Mutants: a plan without its recovery marker, a marker for another view or length, and resume
/// before the marker commits.
// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn a_missing_or_false_marker_is_refused() {
    let quorums = super::quorums(THREE);
    let reports = reports_in(crate::tests::support::NEXT_VIEW, &[(0, vec![op(0)]), (1, vec![op(0)])]);
    let correct = plan(&reports, &[]);
    let mut unmarked = correct.clone();
    unmarked.marker.kind = crate::acceleration::recover::MarkerKind::NoOp;
    let mut gate = paused(&[]);
    assert_eq!(gate.agree(&unmarked, evidence(&reports, &[], &quorums)), Err(Issue::MarkerMismatch));
    let mut elsewhere = correct.clone();
    elsewhere.marker.base_view = LATER_VIEW;
    assert_eq!(gate.agree(&elsewhere, evidence(&reports, &[], &quorums)), Err(Issue::ViewMismatch));
    gate.agree(&correct, evidence(&reports, &[], &quorums)).expect("agree");
    gate.observe_base_commit(&op(0)).expect("commit a");
    let mut longer = correct.marker;
    longer.sealed_commands += 1;
    assert_eq!(gate.commit_marker(&longer), Err(Issue::MarkerMismatch));
    assert_eq!(gate.resume(crate::tests::support::NEXT_VIEW), Err(Issue::ResumeBeforeMarker));
    assert!(!gate.admits_new_view_work());
    let empty = plan(&reports_in(crate::tests::support::NEXT_VIEW, &[(0, Vec::new()), (1, Vec::new())]), &[]);
    assert_eq!(empty.marker.kind, crate::acceleration::recover::MarkerKind::NoOp);
    assert_eq!(empty.marker.reference(), "noop-marker:view-2:sealed-0");
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn recovery_reports_must_come_from_a_quorum_of_distinct_admitted_replicas_in_one_view() {
    let quorums = super::quorums(THREE);
    let plan_of = |reports: &[Report]| crate::acceleration::recover::plan_recovery(reports, &[], &quorums);
    let view = crate::tests::support::NEXT_VIEW;
    assert_eq!(plan_of(&reports_in(view, &[(0, Vec::new())])), Err(Issue::InsufficientRecoveryReports));
    let twice = reports_in(view, &[(0, Vec::new()), (0, Vec::new())]);
    assert_eq!(plan_of(&twice), Err(Issue::DuplicateRecoveryReport));
    let outsider = reports_in(view, &[(0, Vec::new()), (THREE, Vec::new())]);
    assert_eq!(plan_of(&outsider), Err(Issue::UnknownRecoveryReporter));
    let mut mixed = reports_in(view, &[(0, Vec::new()), (1, Vec::new())]);
    mixed[1].base_view = LATER_VIEW;
    assert_eq!(plan_of(&mixed), Err(Issue::ViewMismatch));
    let rejection = crate::Rejection::from(Issue::RecoveredOutOfOrder);
    assert_eq!(alloc::format!("{rejection}"), "view-change-recovery:recovered-out-of-order");
}
