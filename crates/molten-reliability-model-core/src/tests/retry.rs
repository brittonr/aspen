//! Retries under one logical operation.

// r[verify molten.testing.live_cohort_bounded_retries]
#[test]
fn pre_effect_denied_attempt_may_be_retried_under_its_logical_operation() {
    let input = super::support::admitted();
    let plan = crate::generator::generate(&input).expect("admitted plan");
    let operation = &plan.operations[0];
    let mut history = super::support::history(&input);
    let mut denied = super::support::observation(crate::history::PublicOutcome::PreEffectDenied);
    (denied.started_ns, denied.completed_ns) = (0, 1);
    let denied = crate::history::project_attempt(&input, operation, &denied).expect("denied pair");
    history.events.splice(0..2, denied);
    let mut retry = super::support::observation(crate::history::PublicOutcome::Timeout);
    (retry.ordinal, retry.event_index) = (1, history.events.len() as u64);
    (retry.started_ns, retry.completed_ns) = (1000, 1001);
    let retried = crate::history::project_attempt(&input, operation, &retry).expect("retry pair");
    assert!(matches!(&retried[0], crate::history::Event::Invoke { retry_of_attempt: Some(previous), .. }
        if *previous == crate::history::attempt_id(operation, 0)));
    history.events.extend(retried);
    history.completeness.invocations += 1;
    history.completeness.completions += 1;
    assert_eq!(super::support::validate(&input, &plan, &history), Ok(()));
}
