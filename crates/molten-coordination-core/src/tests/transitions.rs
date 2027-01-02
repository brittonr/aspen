//! Lock and election transitions applied without Redb or `std`: deterministic state updates and
//! fencing tokens bound to the control-registry commit receipt, plus their refusals.

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn lock_acquire_issues_a_commit_bound_fencing_token_and_contention_is_denied() {
    let mut runtime = super::harness::runtime_at(10);
    let acquired = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_LOCK,
            operation: crate::vocab::OP_ACQUIRE,
            key: "resource:a",
            session: "holder",
            sequence: 1,
            payload: super::harness::lease_payload(20),
        }),
    );
    assert_eq!(acquired.receipt.decision, "pass");
    assert_eq!(acquired.receipt.transition_kind, crate::voucher::TRANSITION_KIND_ADVANCE);
    let token = acquired.token.expect("fencing token");
    assert_eq!(acquired.raft_commit_ref.as_deref(), Some(token.commit_receipt_ref.as_str()));
    let lock = &runtime.state.locks["resource:a"];
    assert_eq!(lock.token_ref, token.token_ref);
    assert_eq!(lock.lease_expires_at, 30);
    assert_eq!(runtime.state.time_ticks, 10);
    let contended = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_LOCK,
            operation: crate::vocab::OP_ACQUIRE,
            key: "resource:a",
            session: "other",
            sequence: 2,
            payload: None,
        }),
    );
    assert_eq!(contended.receipt.decision, "deny");
    assert_eq!(contended.receipt.transition_kind, crate::voucher::TRANSITION_KIND_DENY_PRESERVE);
    assert!(contended.receipt.diagnostics[0].contains("already held by holder until clock tick 30"));
    assert_eq!(runtime.state.locks["resource:a"].token, token.token);
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn stale_token_release_is_denied_and_the_current_token_releases() {
    let mut runtime = super::harness::runtime_at(1);
    let token = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_LOCK,
            operation: crate::vocab::OP_ACQUIRE,
            key: "resource:b",
            session: "holder",
            sequence: 1,
            payload: None,
        }),
    )
    .token
    .expect("token");
    let stale = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_LOCK,
            operation: crate::vocab::OP_RELEASE,
            key: "resource:b",
            session: "holder",
            sequence: 2,
            payload: super::harness::token_payload(token.token + 1),
        }),
    );
    assert_eq!(stale.receipt.decision, "deny");
    assert!(stale.receipt.diagnostics[0].starts_with("invalid harness artifact: stale fencing token"));
    let released = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_LOCK,
            operation: crate::vocab::OP_RELEASE,
            key: "resource:b",
            session: "holder",
            sequence: 3,
            payload: super::harness::token_payload(token.token),
        }),
    );
    assert_eq!(released.receipt.decision, "pass");
    assert!(runtime.state.locks.is_empty());
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn election_grants_one_leader_with_increasing_tokens_and_expires_on_the_clock() {
    let mut runtime = super::harness::runtime_at(100);
    let leader = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_ELECTION,
            operation: crate::vocab::OP_ELECT,
            key: "election:a",
            session: "a",
            sequence: 1,
            payload: super::harness::lease_payload(5),
        }),
    )
    .token
    .expect("token");
    let rival = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_ELECTION,
            operation: crate::vocab::OP_ELECT,
            key: "election:a",
            session: "b",
            sequence: 2,
            payload: None,
        }),
    );
    assert_eq!(rival.receipt.decision, "deny");
    let early = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_ELECTION,
            operation: crate::vocab::OP_EXPIRE,
            key: "election:a",
            session: "b",
            sequence: 3,
            payload: None,
        }),
    );
    assert_eq!(early.receipt.decision, "deny");
    runtime.install_clock_for_test(super::harness::TestClock::at(105));
    assert_eq!(
        super::harness::applied(
            &mut runtime,
            &super::harness::request(super::harness::RequestSpec {
                service: crate::vocab::SERVICE_ELECTION,
                operation: crate::vocab::OP_EXPIRE,
                key: "election:a",
                session: "b",
                sequence: 4,
                payload: None
            })
        )
        .receipt
        .decision,
        "pass"
    );
    let successor = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_ELECTION,
            operation: crate::vocab::OP_ELECT,
            key: "election:a",
            session: "b",
            sequence: 5,
            payload: None,
        }),
    )
    .token
    .expect("token");
    assert!(successor.token > leader.token);
    let resign = super::harness::applied(
        &mut runtime,
        &super::harness::request(super::harness::RequestSpec {
            service: crate::vocab::SERVICE_ELECTION,
            operation: crate::vocab::OP_RESIGN,
            key: "election:a",
            session: "a",
            sequence: 6,
            payload: super::harness::token_payload(successor.token),
        }),
    );
    assert_eq!(resign.receipt.decision, "deny");
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn duplicate_operations_replay_and_conflicting_duplicates_are_denied_without_advancing() {
    let mut runtime = super::harness::runtime_at(1);
    let acquire = super::harness::request(super::harness::RequestSpec {
        service: crate::vocab::SERVICE_LOCK,
        operation: crate::vocab::OP_ACQUIRE,
        key: "resource:c",
        session: "holder",
        sequence: 1,
        payload: None,
    });
    let first = super::harness::applied(&mut runtime, &acquire);
    let state_ref = crate::capture::snapshot_from_state(&runtime.state).expect("snapshot").state_ref;
    let replay = super::harness::applied(&mut runtime, &acquire);
    assert_eq!(replay.receipt.transition_kind, crate::voucher::TRANSITION_KIND_DUPLICATE_REPLAY);
    assert_eq!(replay.receipt.prior_receipt_ref.as_deref(), Some(first.receipt.receipt_ref.as_str()));
    let mut conflicting = crate::petition::parse_control_request(&acquire).expect("parse");
    conflicting.key = "resource:other".into();
    let conflicting = crate::petition::control_request_value(&crate::petition::ControlRequestInput {
        service: conflicting.service,
        operation: conflicting.operation,
        key: conflicting.key,
        client_session: conflicting.client_session,
        operation_id_ref: conflicting.operation_id_ref,
        read_consistency_mode: conflicting.read_consistency_mode,
        payload: conflicting.payload,
        authority_refs: conflicting.authority_refs,
        resource_refs: conflicting.resource_refs,
        policy_refs: conflicting.policy_refs,
    })
    .expect("conflicting request");
    let denied = super::harness::applied(&mut runtime, &conflicting);
    assert_eq!(denied.receipt.transition_kind, crate::voucher::TRANSITION_KIND_CONFLICTING_DUPLICATE);
    assert_eq!(crate::capture::snapshot_from_state(&runtime.state).expect("snapshot").state_ref, state_ref);
}

// r[verify molten.coordination.truthful_tokens_assertions_and_expiry]
#[test]
fn a_failing_clock_port_returns_its_error_and_records_nothing() {
    let mut runtime = super::harness::runtime_at(1);
    runtime.install_clock_for_test(super::harness::TestClock {
        fails: true,
        ..super::harness::TestClock::at(1)
    });
    let acquire = super::harness::request(super::harness::RequestSpec {
        service: crate::vocab::SERVICE_LOCK,
        operation: crate::vocab::OP_ACQUIRE,
        key: "resource:d",
        session: "holder",
        sequence: 1,
        payload: None,
    });
    assert_eq!(
        super::harness::apply(&mut runtime, &acquire),
        Err(crate::machine::RuntimeError::Clock("test clock unavailable"))
    );
    assert!(runtime.receipts.is_empty());
    assert!(runtime.applied_operations.is_empty());
    runtime.install_clock_for_test(super::harness::TestClock::at(2));
    assert_eq!(super::harness::applied(&mut runtime, &acquire).receipt.decision, "pass");
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
/// Drawn lock schedules replayed on two runtimes give identical receipts, and every granted fencing
/// token exceeds every earlier one.
#[hegel::test(test_cases = 32)]
fn hegel_lock_schedules_are_deterministic_with_monotonic_tokens(tc: hegel::TestCase) {
    let steps = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(12));
    let mut first = super::harness::runtime_at(1);
    let mut second = super::harness::runtime_at(1);
    let mut last_token = 0;
    for sequence in 1..=steps {
        let holder = if tc.draw(hegel::generators::booleans()) {
            "a"
        } else {
            "b"
        };
        let current = first.state.locks.get("resource:h").map(|lock| lock.token);
        let value = match current {
            Some(token) => super::harness::request(super::harness::RequestSpec {
                service: crate::vocab::SERVICE_LOCK,
                operation: crate::vocab::OP_RELEASE,
                key: "resource:h",
                session: holder,
                sequence: sequence,
                payload: super::harness::token_payload(token),
            }),
            None => super::harness::request(super::harness::RequestSpec {
                service: crate::vocab::SERVICE_LOCK,
                operation: crate::vocab::OP_ACQUIRE,
                key: "resource:h",
                session: holder,
                sequence: sequence,
                payload: None,
            }),
        };
        let left = super::harness::applied(&mut first, &value);
        let right = super::harness::applied(&mut second, &value);
        assert_eq!(left.receipt.receipt_ref, right.receipt.receipt_ref);
        if let Some(token) = left.token {
            assert!(token.token > last_token);
            last_token = token.token;
        }
    }
    assert_eq!(first.state, second.state);
}
