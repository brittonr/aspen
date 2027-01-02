//! Service tests that carry a completed or unresolved shutdown into the next run.

#[test]
fn service_propagates_unresolved_historical_shutdown_without_stopping_current_run() {
    // r[verify molten.audit_f14.duplicate_scope]
    // r[verify molten.audit_f14.preserve_state]
    // r[verify molten.audit_f14.validation]
    let workspace =
        crate::test_support::process_workspace("node-service-historical-shutdown").expect("isolated workspace");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &workspace,
        node_id: "node:service-historical",
    })
    .expect("initialize");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &workspace },
    )
    .expect("first run");
    let request = super::super::super::lifecycle::running::shutdown_request().expect("shutdown request");
    super::super::stages::mailbox::submit_and_dispatch(&workspace, &request.value);
    let old_completion = std::fs::read(workspace.join(super::super::super::store::tracking::CURRENT_RUN_SHUTDOWN_FILE))
        .expect("first completion");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &workspace },
    )
    .expect("restart");
    std::fs::write(workspace.join(super::super::super::store::tracking::CURRENT_RUN_SHUTDOWN_FILE), old_completion)
        .expect("restore historical observation");
    let active_lock = std::fs::read(workspace.join(super::super::super::vocabulary::settings::CONTROL_LOCK_FILE))
        .expect("current active lock");
    super::super::super::lifecycle::submission::submit_control_request(
        &super::super::super::vocabulary::requests::ControlSubmitInput {
            state_root: &workspace,
            request_value: &request.value,
        },
    )
    .expect("queue duplicate");
    let served = super::super::super::ops::serving::serve_control(
        &super::super::super::vocabulary::requests::ControlServeInput {
            state_root: &workspace,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            max_ticks: 1,
            tick_interval_ms: super::super::super::vocabulary::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
            max_requests_per_tick: 1,
            supervisor_policy_value: None,
            stop_marker: None,
        },
    )
    .expect("service records unresolved loop");
    assert_eq!(served.decision, "deny");
    assert!(!served.has_stopped);
    assert_eq!(
        std::fs::read(workspace.join(super::super::super::vocabulary::settings::CONTROL_LOCK_FILE))
            .expect("preserved lock"),
        active_lock
    );
    assert!(!workspace.join(super::super::super::vocabulary::settings::SHUTDOWN_FILE).exists());
}

#[test]
fn service_preserves_completed_shutdown_when_pending_work_denies_the_loop() {
    // r[verify molten.audit_f14.current_binding]
    // r[verify molten.audit_f14.validation]
    let workspace =
        crate::test_support::process_workspace("node-service-completed-with-pending").expect("isolated workspace");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &workspace,
        node_id: "node:completed-with-pending",
    })
    .expect("initialize");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &workspace },
    )
    .expect("run node");
    let policies =
        [
            super::super::super::store::storage::local_ref("node-control-policy", crate::codec::FieldLabel("shutdown"))
                .expect("policy"),
        ];
    let resources =
        [
            super::super::super::store::storage::local_ref(
                "node-control-resource",
                crate::codec::FieldLabel("shutdown"),
            )
            .expect("resource"),
        ];
    for suffix in ["first-pending", "second-pending"] {
        let authority = [super::super::super::store::storage::local_ref(
            "node-control-authority",
            crate::codec::FieldLabel(suffix),
        )
        .expect("authority")];
        let request = super::super::halt::halts::shutdown_request_with_refs(&authority, &policies, &resources);
        super::super::super::lifecycle::submission::submit_control_request(
            &super::super::super::vocabulary::requests::ControlSubmitInput {
                state_root: &workspace,
                request_value: &request.value,
            },
        )
        .expect("queue distinct shutdown");
    }
    let served = super::super::super::ops::serving::serve_control(
        &super::super::super::vocabulary::requests::ControlServeInput {
            state_root: &workspace,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            max_ticks: 1,
            tick_interval_ms: super::super::super::vocabulary::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
            max_requests_per_tick: 1,
            supervisor_policy_value: None,
            stop_marker: None,
        },
    )
    .expect("service observes completed shutdown and pending work");
    assert_eq!(served.decision, "deny");
    assert!(served.has_stopped, "pending-work denial cannot erase current-run shutdown completion");
    assert!(!workspace.join(super::super::super::vocabulary::settings::CONTROL_LOCK_FILE).exists());
    assert!(workspace.join(super::super::super::store::tracking::CURRENT_RUN_SHUTDOWN_FILE).is_file());
}
