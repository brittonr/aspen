//! Control inbox dispatch tests and their helpers.

#[test]
fn control_inbox_dispatch_imports_receipts_and_denies_missing_operation_payloads() {
    let root = initialized_control_root(super::super::RootIdentity {
        label: "node-control-socket",
        node_id: "node:control",
    });
    let status = assert_status_dispatch(&root);
    assert_missing_payload_denied(&root, &status);
    assert_missing_authority_denied(&root, &status);
    assert_shutdown_dispatch(&root);
    assert_dispatch_requires_lock(&root);
}

pub(in super::super) fn initialized_control_root(identity: super::super::RootIdentity<'_>) -> std::path::PathBuf {
    let root = super::super::services::fixtures::temp_dir(identity.label);
    super::super::super::lifecycle::bootstrapping::init_local(&super::super::super::vocabulary::requests::InitInput {
        state_root: &root,
        node_id: identity.node_id,
    })
    .expect("init node");
    super::super::super::lifecycle::running::run_local_fixture_for_tests(
        &super::super::super::vocabulary::requests::RunInput { state_root: &root },
    )
    .expect("run node");
    root
}

pub(in super::super) fn submit_and_dispatch(
    root: &std::path::Path,
    request_value: &preserves::IOValue,
) -> super::super::super::vocabulary::outcomes::ControlDispatch {
    let submitted = super::super::super::lifecycle::submission::submit_control_request(
        &super::super::super::vocabulary::requests::ControlSubmitInput {
            state_root: root,
            request_value,
        },
    )
    .expect("submit request");
    let state_root = crate::node_state::DirectoryRoot::open(root).expect("open node state root");
    let inbox = state_root.control_inbox().expect("open control inbox");
    assert!(
        inbox
            .try_exists(&crate::node_state::RelativePath::parse(&submitted.inbox_entry).expect("inbox entry"))
            .expect("inspect inbox entry")
    );
    let dispatched = super::super::super::lifecycle::submission::dispatch_control_request_entry(
        &super::super::super::vocabulary::requests::ControlDispatchEntryInput {
            state_root: root,
            request_entry: Some(&submitted.inbox_entry),
        },
    )
    .expect("dispatch request");
    assert_eq!(dispatched.request_ref, submitted.request_ref);
    dispatched
}

fn assert_status_dispatch(root: &std::path::Path) -> crate::kernel::ControlRequest {
    let request = super::super::super::lifecycle::running::status_request().expect("status request");
    let dispatched = submit_and_dispatch(root, &request.value);
    assert_eq!(dispatched.operation, "status");
    let receipt = crate::kernel::parse_control_receipt(&dispatched.control_receipt_value).expect("control receipt");
    assert_eq!(receipt.decision, "pass");
    assert_eq!(receipt.request_ref, request.request_ref);
    assert_ledger_contains(root, &[
        "node-control-request",
        "node-control-queue-receipt",
        "node-health-receipt",
        "node-control-receipt",
    ]);
    request
}

fn assert_ledger_contains(root: &std::path::Path, expected: &[&str]) {
    let kinds = crate::journal::list_artifacts(&root.join("ledger"))
        .expect("list ledger")
        .into_iter()
        .map(|entry| entry.artifact_kind)
        .collect::<Vec<_>>();
    for expected_kind in expected {
        assert!(kinds.iter().any(|kind| kind.as_str() == *expected_kind), "missing ledger kind {expected_kind}");
    }
}

fn assert_missing_payload_denied(root: &std::path::Path, status: &crate::kernel::ControlRequest) {
    let target_ref =
        super::super::super::store::storage::local_ref("install-target", crate::codec::FieldLabel("fixture"))
            .expect("target ref");
    let install_value = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "install",
        target_ref: Some(&target_ref),
        payload_ref: None,
        authority_refs: &status.authority_refs,
        policy_refs: &status.policy_refs,
        resource_refs: &status.resource_refs,
        evidence_refs: &[],
    })
    .expect("install request");
    let dispatch = submit_and_dispatch(root, &install_value);
    let receipt = crate::kernel::parse_control_receipt(&dispatch.control_receipt_value).expect("install receipt");
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("requires payload ref")));
}

fn assert_missing_authority_denied(root: &std::path::Path, status: &crate::kernel::ControlRequest) {
    let missing_authority = crate::kernel::control_request_value(&crate::kernel::ControlRequestValueInput {
        operation: "status",
        target_ref: None,
        payload_ref: None,
        authority_refs: &[],
        policy_refs: &status.policy_refs,
        resource_refs: &status.resource_refs,
        evidence_refs: &[],
    })
    .expect("missing authority request");
    let dispatch = submit_and_dispatch(root, &missing_authority);
    let receipt = crate::kernel::parse_control_receipt(&dispatch.control_receipt_value).expect("missing receipt");
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("authority refs missing")));
}

fn assert_shutdown_dispatch(root: &std::path::Path) {
    let request = super::super::super::lifecycle::running::shutdown_request().expect("shutdown request");
    let dispatch = submit_and_dispatch(root, &request.value);
    let receipt = crate::kernel::parse_control_receipt(&dispatch.control_receipt_value).expect("shutdown receipt");
    assert_eq!(receipt.decision, "pass");
    assert!(!root.join(super::super::super::vocabulary::settings::CONTROL_LOCK_FILE).exists());
}

fn assert_dispatch_requires_lock(root: &std::path::Path) {
    let error = super::super::super::lifecycle::submission::dispatch_control_request_entry(
        &super::super::super::vocabulary::requests::ControlDispatchEntryInput {
            state_root: root,
            request_entry: None,
        },
    )
    .expect_err("dispatch requires lock");
    assert!(error.to_string().contains("active node lock"));
}
