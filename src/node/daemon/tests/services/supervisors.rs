//! Supervisor policy, lock portability, and heartbeat tests.

#[test]
fn control_supervisor_policy_recovers_stale_lock_and_bounds_shutdown() {
    let root =
        super::super::mailbox::initialized_control_root("node-control-supervisor-policy", "node:supervisor-policy");
    write_active_service_lock(&root, "stale");
    let policy_refs =
        vec![super::super::super::storage::local_ref("node-control-supervisor-policy", "recover").expect("policy ref")];
    let recover_policy = recovering_policy(&policy_refs);

    let recovered = super::super::super::serving::serve_control(&super::super::super::requests::ControlServeInput {
        state_root: &root,
        topic: super::super::super::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        max_ticks: 1,
        tick_interval_ms: super::super::super::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        max_requests_per_tick: 1,
        supervisor_policy_value: Some(&recover_policy),
        stop_marker: None,
    })
    .expect("recover stale lock");
    assert_eq!(recovered.decision, "pass");
    assert_eq!(recovered.supervisor_receipt_refs.len(), 2);
    assert!(recovered.supervisor_policy_ref.is_some());
    assert!(!root.join(super::super::super::settings::CONTROL_SERVICE_LOCK_FILE).exists());
    let restart_once = super::super::super::serving::serve_control(&super::super::super::requests::ControlServeInput {
        state_root: &root,
        topic: super::super::super::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        max_ticks: 1,
        tick_interval_ms: super::super::super::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        max_requests_per_tick: 1,
        supervisor_policy_value: Some(&recover_policy),
        stop_marker: None,
    })
    .expect("allowed restart");
    assert_eq!(restart_once.decision, "pass");
    // r[verify molten.node.control_service_denied_run_pacing]
    let interval_ms = super::super::super::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS;
    let mut restart_input = super::super::clock::serve_input(&root, 1, interval_ms);
    restart_input.supervisor_policy_value = Some(&recover_policy);
    let restart_clock = super::super::clock::ManualWait::new();
    let restart_denied =
        super::super::clock::serve_paced(&restart_input, &restart_clock).expect("bounded restart denial");
    assert_eq!(restart_denied.decision, "deny");
    assert_eq!(restart_denied.ticks, 0);
    assert_eq!(restart_clock.now(), interval_ms, "a restart-bound denial is held to one interval");
    let restart_denied_text =
        crate::codec::to_text(&restart_denied.service_receipt_value).expect("restart denial receipt text");
    assert!(restart_denied_text.contains("restart attempts"));

    let shutdown = super::super::super::running::shutdown_request().expect("shutdown request");
    super::super::super::submission::submit_control_request(&super::super::super::requests::ControlSubmitInput {
        state_root: &root,
        request_value: &shutdown.value,
    })
    .expect("submit shutdown");
    let tight_policy = bounded_shutdown_policy(&policy_refs);
    let stopped = super::super::super::serving::serve_control(&super::super::super::requests::ControlServeInput {
        state_root: &root,
        topic: super::super::super::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        max_ticks: 4,
        tick_interval_ms: super::super::super::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        max_requests_per_tick: 1,
        supervisor_policy_value: Some(&tight_policy),
        stop_marker: None,
    })
    .expect("shutdown serve");
    assert_eq!(stopped.decision, "deny");
    assert!(stopped.has_stopped);
    assert_eq!(stopped.supervisor_receipt_refs.len(), 2);
    let text = crate::codec::to_text(&stopped.service_receipt_value).expect("service receipt text");
    assert!(text.contains("exceeded supervisor bound"));
}

#[test]
fn canonical_lock_identity_is_portable_across_host_state_paths() {
    // r[verify molten.node.cap_std_validation]
    let left_path = crate::test_support::process_workspace("node_lock_portable_left").expect("left workspace");
    let right_path = crate::test_support::process_workspace("node_lock_portable_right").expect("right workspace");
    let left = crate::node_state::DirectoryRoot::open(&left_path).expect("left root");
    let right = crate::node_state::DirectoryRoot::open(&right_path).expect("right root");
    let startup_ref = super::super::super::storage::local_ref("node-startup", "portable-lock").expect("startup ref");
    let run_ref = super::super::super::storage::local_ref("node-run", "portable-lock").expect("run ref");
    let left_value = super::super::super::leases::active_lock_value(&left, &startup_ref, &run_ref).expect("left lock");
    let right_value =
        super::super::super::leases::active_lock_value(&right, &startup_ref, &run_ref).expect("right lock");

    assert_eq!(left_value, right_value);
    let text = crate::codec::to_text(&left_value).expect("lock text");
    assert!(!text.contains(left_path.to_string_lossy().as_ref()));
    assert!(!text.contains(right_path.to_string_lossy().as_ref()));
}

fn write_active_service_lock(root: &std::path::Path, service_suffix: &str) {
    let state_root = crate::node_state::DirectoryRoot::open(root).expect("open node state root");
    let startup = super::super::super::leases::current_startup_receipt(&state_root).expect("startup");
    let identity = crate::credential::parse_identity(
        &super::super::super::storage::read_preserves(
            &state_root,
            &crate::node_state::RelativePath::parse(super::super::super::settings::IDENTITY_FILE)
                .expect("identity path"),
        )
        .expect("identity"),
    )
    .expect("parse identity");
    let service_run_ref =
        super::super::super::storage::local_ref("node-control-service-run", service_suffix).expect("service run ref");
    let lock_value =
        super::super::super::services::service_lock_value(&super::super::super::services::ServiceLockValueInput {
            startup_receipt_ref: &startup.receipt_ref,
            node_id: &identity.node_id,
            topic: super::super::super::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            max_ticks: 1,
            max_requests_per_tick: 1,
            service_run_ref: &service_run_ref,
            is_native_hosting_selected: false,
        })
        .expect("service lock");
    super::super::super::storage::write_preserves(
        &state_root,
        &crate::node_state::RelativePath::parse(super::super::super::settings::CONTROL_SERVICE_LOCK_FILE)
            .expect("service lock path"),
        &lock_value,
    )
    .expect("write service lock");
}

fn serve_supervised(root: &std::path::Path, policy: &preserves::IOValue) -> crate::failures::Result<ServeOutcome> {
    super::super::super::serving::serve_control(&super::super::super::requests::ControlServeInput {
        state_root: root,
        topic: super::super::super::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        max_ticks: 1,
        tick_interval_ms: super::super::super::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        max_requests_per_tick: 1,
        supervisor_policy_value: Some(policy),
        stop_marker: None,
    })
}

type ServeOutcome = super::super::super::outcomes::ControlServe;

fn service_run_receipts(root: &std::path::Path) -> usize {
    std::fs::read_dir(root.join(super::super::super::settings::CONTROL_SERVICE_DIR))
        .expect("service directory")
        .filter(|entry| {
            let name = entry.as_ref().expect("entry").file_name();
            name.to_string_lossy().ends_with(".service-run-receipt.preserves")
        })
        .count()
}

#[test]
fn a_cut_service_run_receipt_leaves_no_receipt_and_supervised_runs_continue() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::mailbox::initialized_control_root("node-cut-service-run-receipt", "node:cut-receipt");
    let policy_refs =
        vec![super::super::super::storage::local_ref("node-control-supervisor-policy", "cut").expect("ref")];
    let policy = recovering_policy(&policy_refs);
    molten_node_host::node_state::publication_seam::set_interrupt(|name| {
        name.ends_with(".service-run-receipt.preserves")
    });
    let cut = serve_supervised(&root, &policy);
    molten_node_host::node_state::publication_seam::clear_interrupt();
    let error = cut.expect_err("the power cut interrupts the receipt");
    assert!(error.to_string().contains("interrupted before commit"), "{error}");
    assert_eq!(service_run_receipts(&root), 0, "absent, not empty");

    let next = serve_supervised(&root, &policy).expect("a later supervised run is not wedged");
    assert_eq!(next.decision, "pass");
    assert_eq!(service_run_receipts(&root), 1);
}

#[test]
fn a_torn_service_run_receipt_is_named_when_it_denies_a_supervised_run() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::mailbox::initialized_control_root("node-torn-service-run-receipt", "node:torn-receipt");
    let leaf = "legacy.service-run-receipt.preserves";
    std::fs::write(root.join(super::super::super::settings::CONTROL_SERVICE_DIR).join(leaf), b"")
        .expect("tear a receipt");
    let policy_refs =
        vec![super::super::super::storage::local_ref("node-control-supervisor-policy", "torn").expect("ref")];
    let error = serve_supervised(&root, &recovering_policy(&policy_refs)).expect_err("a torn receipt still denies");
    let torn = format!("torn node-state record control/service/{leaf}: empty (0 bytes)");
    assert!(error.to_string().contains(&torn), "{error}");
}

fn recovering_policy(policy_refs: &[String]) -> preserves::IOValue {
    super::super::super::supervision::control_supervisor_policy_value(
        &super::super::super::requests::ControlSupervisorPolicyInput {
            max_restarts: 1,
            restart_window_ticks: 1,
            heartbeat_timeout_ticks: 1,
            shutdown_drain_ticks: 1,
            stale_lock_recovery: true,
            policy_refs,
            evidence_refs: &[],
        },
    )
    .expect("recover policy")
}

fn bounded_shutdown_policy(policy_refs: &[String]) -> preserves::IOValue {
    super::super::super::supervision::control_supervisor_policy_value(
        &super::super::super::requests::ControlSupervisorPolicyInput {
            max_restarts: 0,
            restart_window_ticks: 1,
            heartbeat_timeout_ticks: 1,
            shutdown_drain_ticks: 0,
            stale_lock_recovery: false,
            policy_refs,
            evidence_refs: &[],
        },
    )
    .expect("tight policy")
}

#[test]
fn control_service_heartbeats_continue_and_shutdown_stops() {
    let root = super::super::fixtures::temp_dir("node-control-service-shutdown");
    super::super::super::bootstrapping::init_local(&super::super::super::requests::InitInput {
        state_root: &root,
        node_id: "node:service-shutdown",
    })
    .expect("init node");
    super::super::super::running::run_local_fixture_for_tests(&super::super::super::requests::RunInput {
        state_root: &root,
    })
    .expect("run node");
    let idle = super::super::clock::serve_paced(
        &super::super::clock::serve_input(
            &root,
            2,
            super::super::super::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        ),
        &super::super::clock::ManualWait::new(),
    )
    .expect("idle serve");
    assert_eq!(idle.decision, "pass");
    assert_eq!(idle.heartbeat_receipt_refs.len(), 2);
    assert_eq!(idle.loop_receipt_refs.len(), 2);
    assert!(!idle.has_stopped);

    let shutdown = super::super::super::running::shutdown_request().expect("shutdown request");
    super::super::super::submission::submit_control_request(&super::super::super::requests::ControlSubmitInput {
        state_root: &root,
        request_value: &shutdown.value,
    })
    .expect("submit shutdown");
    let stopped = super::super::super::serving::serve_control(&super::super::super::requests::ControlServeInput {
        state_root: &root,
        topic: super::super::super::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        max_ticks: 4,
        tick_interval_ms: super::super::super::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        max_requests_per_tick: 1,
        supervisor_policy_value: None,
        stop_marker: None,
    })
    .expect("shutdown serve");
    assert_eq!(stopped.decision, "pass");
    assert!(stopped.has_stopped);
    assert_eq!(stopped.processed_request_refs.len(), 1);
    assert!(!root.join(super::super::super::settings::CONTROL_LOCK_FILE).exists());
    assert!(!root.join(super::super::super::settings::CONTROL_SERVICE_LOCK_FILE).exists());
}
