//! The service-state assertion projection over the single mapping table.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn assertions(values: Vec<ServiceStateAssertion>) -> ServiceAssertionSet {
    ServiceAssertionSet::from_values(values).expect("service assertions")
}

fn project(
    lifecycle_state: Option<State>,
    extension_phase: Option<&str>,
    readiness: Option<ServiceReadinessOutcome>,
    completed_normally: bool,
    user_defined: &[String],
) -> ServiceAssertionSet {
    project_service_assertions(&ServiceAssertionInput {
        lifecycle_state,
        extension_phase,
        readiness,
        completed_normally,
        user_defined,
    })
    .expect("projected service assertions")
}

fn readiness_outcome(local_value: &str) -> ServiceReadinessOutcome {
    match local_value {
        "ready" => ServiceReadinessOutcome::Ready,
        "failed" => ServiceReadinessOutcome::Failed,
        other => panic!("unexpected readiness row {other}"),
    }
}

pub(super) fn project_row(row: &ServiceStateMappingRow, completed_normally: bool) -> ServiceAssertionSet {
    let (lifecycle_state, extension_phase, readiness) = match row.vocabulary {
        ServiceStateVocabulary::Lifecycle => (State::from_as_str(row.local_value), None, None),
        ServiceStateVocabulary::Extension => (None, Some(row.local_value), None),
        ServiceStateVocabulary::Readiness => (None, None, Some(readiness_outcome(row.local_value))),
    };
    project(lifecycle_state, extension_phase, readiness, completed_normally, &[])
}

#[test]
fn one_shot_completion_projects_complete_and_is_up() {
    // r[verify molten.runtime_spine.service_state_union]
    let complete = project(Some(State::Stopped), Some("stopped"), None, true, &[]);
    assert!(complete.contains_complete());
    assert!(complete.is_up());
    assert!(!complete.contains_ready());
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn intentional_stop_is_not_complete() {
    let stopped = project(Some(State::Stopped), None, None, false, &[]);
    assert!(!stopped.contains_complete());
    assert!(!stopped.is_up());
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn ready_service_holds_started_and_ready_together() {
    let ready = project(Some(State::Ready), None, None, false, &[]);
    assert!(ready.contains_ready());
    assert!(ready.contains(&ServiceStateAssertion::Started));
    assert!(ready.is_up());
    assert_eq!(ready.values(), &[ServiceStateAssertion::Started, ServiceStateAssertion::Ready]);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn extension_and_readiness_vocabularies_map_onto_the_shared_set() {
    let extension_ready = project(None, Some("running"), None, false, &[]);
    assert!(extension_ready.contains_ready());
    assert!(extension_ready.contains(&ServiceStateAssertion::Started));

    let readiness_failed = project(None, None, Some(ServiceReadinessOutcome::Failed), false, &[]);
    assert!(readiness_failed.values().contains(&ServiceStateAssertion::Failed));
    assert!(!readiness_failed.is_up());
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn process_that_exits_before_readiness_reports_failed_not_ready() {
    let failed = project(Some(State::Failed), Some("failed"), None, false, &[]);
    assert!(failed.values().contains(&ServiceStateAssertion::Failed));
    assert!(!failed.contains_ready());
    assert!(!failed.is_up());
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn user_defined_state_satisfies_no_built_in_requirement() {
    let custom = project(None, None, None, false, &["migrating".to_string()]);
    assert!(custom.contains_user_defined("migrating"));
    assert!(!custom.contains_ready());
    assert!(!custom.contains_complete());
    assert!(!custom.is_up());
    for requirement in [
        ServiceRequirement::Ready,
        ServiceRequirement::Complete,
        ServiceRequirement::Up,
    ] {
        assert!(!requirement.satisfied_by(&custom));
    }
    assert_eq!(custom.values()[0].as_str(), "migrating");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn projection_does_not_change_the_lifecycle_state() {
    let before = State::Ready;
    let projected = project(Some(before), None, None, false, &[]);
    assert_eq!(before, State::Ready);
    assert!(projected.contains_ready());
}

fn projection_error(extension_phase: Option<&str>, user_defined: &[String]) -> crate::denial::ServiceFsmError {
    project_service_assertions(&ServiceAssertionInput {
        lifecycle_state: None,
        extension_phase,
        readiness: None,
        completed_normally: false,
        user_defined,
    })
    .expect_err("projection denied")
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn projection_rejects_empty_user_defined_state() {
    let error = projection_error(None, &[String::new()]);
    assert!(error.to_string().contains("user-defined service state"));
    let error = projection_error(None, &["x".repeat(129)]);
    assert_eq!(error.to_string(), "user-defined service state exceeds 128 bytes");
    assert!(project(None, None, None, false, &["x".repeat(128)]).contains_user_defined(&"x".repeat(128)));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn projection_rejects_unknown_extension_phase() {
    let error = projection_error(Some("not-a-phase"), &[]);
    assert_eq!(error.to_string(), "unknown system-extension phase not-a-phase");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn assertion_sets_are_bounded_sorted_and_deduplicated() {
    let set = assertions(vec![
        ServiceStateAssertion::Failed,
        ServiceStateAssertion::Started,
        ServiceStateAssertion::Failed,
    ]);
    assert_eq!(set.values(), &[ServiceStateAssertion::Started, ServiceStateAssertion::Failed]);
    let too_many = (0..33).map(|index| ServiceStateAssertion::UserDefined(format!("s{index}"))).collect();
    let error = ServiceAssertionSet::from_values(too_many).expect_err("bounded");
    assert_eq!(error.to_string(), "service assertion count 33 exceeds 32");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn readiness_states_project_without_completion() {
    let ready = project_readiness_state("ready").expect("ready");
    assert_eq!(ready.values(), &[ServiceStateAssertion::Started, ServiceStateAssertion::Ready]);
    let failed = project_readiness_state("failed").expect("failed");
    assert_eq!(failed.values(), &[ServiceStateAssertion::Failed]);
    let unknown = project_readiness_state("stopped").expect("unknown");
    assert!(unknown.values().is_empty());
}
