//! Control loop idempotency and duplicate request tests.

#[test]
fn compatibility_request_path_rejects_directory_authority() {
    // r[verify molten.node.cap_std_request_lifecycle]
    let root = super::super::services::fixtures::temp_dir("node-control-compatibility-path-deny");
    let error = super::super::super::lifecycle::submission::dispatch_control_request(
        &super::super::super::vocabulary::requests::ControlDispatchInput {
            state_root: &root,
            request_path: Some(std::path::Path::new("../outside.preserves")),
        },
    )
    .expect_err("directory-bearing compatibility path must deny");
    assert!(error.to_string().contains("selected state root inbox"));
}

#[test]
fn control_loop_processes_queue_idempotently_and_stops_on_shutdown() {
    type SubmitIn<'a> = super::super::super::vocabulary::requests::ControlSubmitInput<'a>;
    type StepIn<'a> = super::super::super::vocabulary::requests::ControlLoopInput<'a>;
    let root = super::super::services::fixtures::temp_dir("node-control-loop");
    let submit = |request_value: &preserves::IOValue| {
        super::super::super::lifecycle::submission::submit_control_request(&SubmitIn {
            state_root: &root,
            request_value,
        })
    };
    let run_loop = |max_requests: u64| {
        super::super::super::lifecycle::submission::run_control_loop(&StepIn {
            state_root: &root,
            max_requests,
        })
    };
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:loop",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    let status_request = super::super::super::lifecycle::running::status_request().expect("status request");
    submit(&status_request.value).expect("submit status");
    let first_loop = run_loop(1).expect("run one status request");
    assert_eq!(first_loop.processed_request_refs, vec![status_request.request_ref.clone()]);
    assert!(!first_loop.has_stopped);
    assert_eq!(crate::journal::artifact_kind(&first_loop.loop_receipt_value), "node-control-loop-receipt");
    assert_eq!(crate::journal::artifact_kind(&first_loop.heartbeat_receipt_value), "node-control-heartbeat-receipt");

    submit(&status_request.value).expect("resubmit duplicate status");
    let duplicate_loop = run_loop(1).expect("run duplicate status request");
    assert_eq!(duplicate_loop.processed_request_refs, vec![status_request.request_ref.clone()]);
    assert_eq!(duplicate_loop.dispatch_receipt_refs, first_loop.dispatch_receipt_refs);

    let shutdown_request = super::super::super::lifecycle::running::shutdown_request().expect("shutdown request");
    submit(&shutdown_request.value).expect("submit shutdown");
    let shutdown_loop =
        run_loop(super::super::super::vocabulary::settings::DEFAULT_CONTROL_LOOP_REQUESTS).expect("run shutdown");
    assert!(shutdown_loop.has_stopped);
    assert!(!root.join(super::super::super::vocabulary::settings::CONTROL_LOCK_FILE).exists());
    let after_stop = run_loop(1).expect_err("stopped node loop denied");
    assert!(after_stop.to_string().contains("active node lock"));

    let kinds = crate::journal::list_artifacts(&root.join("ledger"))
        .expect("list loop ledger")
        .into_iter()
        .map(|entry| entry.artifact_kind)
        .collect::<Vec<_>>();
    assert!(kinds.iter().any(|kind| kind == "node-control-loop-receipt"));
    assert!(kinds.iter().any(|kind| kind == "node-control-heartbeat-receipt"));
}

#[test]
fn historical_shutdown_duplicate_preserves_current_active_run() {
    // r[verify molten.audit_f14.duplicate_scope]
    // r[verify molten.audit_f14.current_binding]
    // r[verify molten.audit_f14.preserve_state]
    // r[verify molten.audit_f14.validation]
    type SubmitIn<'a> = super::super::super::vocabulary::requests::ControlSubmitInput<'a>;
    type StepIn<'a> = super::super::super::vocabulary::requests::ControlLoopInput<'a>;
    type StartIn<'a> = super::super::super::vocabulary::requests::RunInput<'a>;
    let root =
        crate::test_support::process_workspace("node-shutdown-current-run").expect("create isolated node workspace");
    let submit = |request_value: &preserves::IOValue| {
        super::super::super::lifecycle::submission::submit_control_request(&SubmitIn {
            state_root: &root,
            request_value,
        })
    };
    let run_one = || {
        super::super::super::lifecycle::submission::run_control_loop(&StepIn {
            state_root: &root,
            max_requests: 1,
        })
    };
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:shutdown-current-run",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(&StartIn { state_root: &root })
        .expect("start first run");
    let request = super::super::super::lifecycle::running::shutdown_request().expect("shutdown request");
    submit(&request.value).expect("queue first shutdown");
    let first = run_one().expect("shutdown first run");
    assert!(first.has_stopped);
    let adapter_paths = crate::kernel::REQUIRED_RUNTIME_ADAPTERS
        .iter()
        .map(|name| root.join(format!("receipts/adapter-shutdown-{name}.preserves")))
        .collect::<Vec<_>>();
    let adapter_receipts = adapter_paths
        .iter()
        .map(|path| std::fs::read(path).expect("first shutdown adapter receipt"))
        .collect::<Vec<_>>();
    super::super::super::lifecycle::running::run_local_fixture_for_tests(&StartIn { state_root: &root })
        .expect("start second run");
    let lock_path = root.join(super::super::super::vocabulary::settings::CONTROL_LOCK_FILE);
    let active_lock = std::fs::read(&lock_path).expect("second run lock");
    submit(&request.value).expect("queue exact historical request");
    let duplicate = run_one().expect("process historical duplicate");
    assert!(!duplicate.has_stopped, "historical shutdown cannot stop the restarted run");
    assert_eq!(duplicate.processed_request_refs, vec![request.request_ref]);
    assert_eq!(duplicate.dispatch_receipt_refs, first.dispatch_receipt_refs);
    assert_eq!(std::fs::read(&lock_path).expect("preserved active lock"), active_lock);
    assert!(!root.join(super::super::super::vocabulary::settings::SHUTDOWN_FILE).exists());
    for (path, receipt) in adapter_paths.iter().zip(adapter_receipts.iter()) {
        assert_eq!(&std::fs::read(path).expect("preserved shutdown adapter receipt"), receipt);
    }
    let status = super::super::super::lifecycle::running::status_local(
        &super::super::super::vocabulary::requests::StatusInput { state_root: &root },
    )
    .expect("current status");
    assert_eq!(status.status, "running");
}

#[test]
fn duplicate_request_with_conflicting_archive_fails_closed() {
    let root = super::super::services::fixtures::temp_dir("node-control-duplicate-conflict");
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: "node:duplicate",
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    let status_request = super::super::super::lifecycle::running::status_request().expect("status request");
    let submitted = super::super::super::lifecycle::submission::submit_control_request(
        &super::super::super::vocabulary::requests::ControlSubmitInput {
            state_root: &root,
            request_value: &status_request.value,
        },
    )
    .expect("submit status");
    super::super::super::lifecycle::submission::dispatch_control_request_entry(
        &super::super::super::vocabulary::requests::ControlDispatchEntryInput {
            state_root: &root,
            request_entry: Some(&submitted.inbox_entry),
        },
    )
    .expect("dispatch status");
    let state_root = crate::node_state::DirectoryRoot::open(&root).expect("open node state root");
    super::super::super::store::storage::write_preserves(
        &state_root,
        &super::super::super::store::paths::control_outbox_request_path(&status_request.request_ref)
            .expect("outbox request path"),
        &crate::codec::record("tampered-node-control-request", vec![crate::codec::string("conflict")]),
    )
    .expect("tamper archived request");
    let duplicate = super::super::super::lifecycle::submission::submit_control_request(
        &super::super::super::vocabulary::requests::ControlSubmitInput {
            state_root: &root,
            request_value: &status_request.value,
        },
    )
    .expect("resubmit duplicate");
    let denied = super::super::super::lifecycle::submission::dispatch_control_request_entry(
        &super::super::super::vocabulary::requests::ControlDispatchEntryInput {
            state_root: &root,
            request_entry: Some(&duplicate.inbox_entry),
        },
    )
    .expect_err("conflicting duplicate denied");
    assert!(denied.to_string().contains("conflicts with archived request evidence"));
}
