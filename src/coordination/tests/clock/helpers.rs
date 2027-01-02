use super::super::*;

/// Moves coordination time the only way it moves: the shell installs a later reading of its clock.
pub(in super::super) fn set_clock(runtime: &mut CoordinationRuntime, ticks: u64) {
    runtime.install_clock_for_test(CoordinationClock::fixture(ticks));
}

/// Moves time on an explicit basis, for runtimes that went through a clock basis transition.
pub(in super::super) fn set_clock_on(runtime: &mut CoordinationRuntime, time_basis_ref: &str, ticks: u64) {
    runtime.install_clock_for_test(CoordinationClock::fixture_on_basis(time_basis_ref, ticks).expect("fixture clock"));
}

/// A clock port whose reads fail, as a live adapter does when its capability is unavailable.
#[derive(Debug)]
pub(in super::super) struct FailingClockAdapter;

impl crate::fabric_time::TimerClockAdapter for FailingClockAdapter {
    fn profile_ref(&self) -> &str {
        "failing-clock"
    }

    fn timer_domain(&self) -> crate::fabric_time::TimeDomain {
        crate::fabric_time::TimeDomain::Monotonic
    }

    fn now_ticks(&mut self) -> crate::fabric::BoundaryResult<u64> {
        Err(crate::fabric::BoundaryError::capability("coordination test clock unavailable"))
    }

    fn await_ticks(&mut self, _target_ticks: u64) -> crate::fabric::BoundaryResult<u64> {
        Err(crate::fabric::BoundaryError::capability("coordination test clock unavailable"))
    }
}

/// Commits `sequences.len()` unrelated registry updates, the hostile stream a non-holder can
/// produce.
pub(in super::super) fn commit_unrelated(runtime: &mut CoordinationRuntime, sequences: std::ops::Range<u64>) {
    debug_assert!(sequences.start < sequences.end);
    let endpoint = record("endpoint", vec![
        string(fixture_ref("clock-endpoint")),
        string(fixture_ref("clock-evidence")),
    ]);
    for sequence in sequences {
        apply_generated_request(
            runtime,
            &request(
                Service(SERVICE_REGISTRY),
                Op(OP_REGISTER),
                "svc:clock",
                Session("hostile"),
                sequence,
                Some(endpoint.clone()),
            ),
            COORDINATION_DECISION_PASS,
        );
    }
    debug_assert!(!runtime.state.time_basis_ref.is_empty());
}

pub(in super::super) fn token_payload(token: u64) -> PackedValue {
    record("token", vec![u64_value(token)])
}

pub(in super::super) fn commit_intent(result: &ControlApplyResult) -> &PackedValue {
    result
        .evidence_values
        .iter()
        .find(|value| artifact_kind(value) == "coordination-commit-intent")
        .expect("commit intent evidence")
}

pub(in super::super) fn registry_target_ref(
    runtime: &CoordinationRuntime,
    service: Service,
    key: &str,
) -> Option<String> {
    let (auth, resources, _policies) = refs();
    crate::quorum::read_control_registry(&crate::quorum::ControlRegistryReadInput {
        runtime: &runtime.raft,
        read_consistency_mode: READ_CONSISTENCY_LOCAL_COMMITTED.to_string(),
        namespace: control_namespace(service.0),
        name: key.to_string(),
        authority_refs: auth,
        resource_refs: resources,
    })
    .expect("registry read")
    .target_ref
}

pub(super) fn assert_crashed_leader_expires_on_clock_and_admits_third(
    runtime: &mut CoordinationRuntime,
    key: &str,
    successor_token: u64,
) {
    assert!(!key.is_empty());
    apply_generated_denial(
        runtime,
        &request(Service(SERVICE_ELECTION), Op(OP_EXPIRE), key, Session("leader-c"), 8, Some(presented_time(30))),
        "takes no payload",
    );
    commit_unrelated(runtime, 1_000..1_100);
    set_clock(runtime, 29);
    apply_generated_denial(
        runtime,
        &request(Service(SERVICE_ELECTION), Op(OP_EXPIRE), key, Session("leader-c"), 9, None),
        "is unexpired",
    );
    set_clock(runtime, 30);
    apply_generated_request(
        runtime,
        &request(Service(SERVICE_ELECTION), Op(OP_EXPIRE), key, Session("leader-c"), 10, None),
        COORDINATION_DECISION_PASS,
    );
    let third = apply_generated_request(
        runtime,
        &request(Service(SERVICE_ELECTION), Op(OP_ELECT), key, Session("leader-c"), 11, Some(lease(10))),
        COORDINATION_DECISION_PASS,
    );
    assert!(third.token.expect("third token").token > successor_token);
}
