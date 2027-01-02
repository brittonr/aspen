//! Unclean-run classifications that must deny, changing nothing but their denial receipt.

const RESTART_DENIED: &str = "node daemon restart denied: previous startup has no clean shutdown receipt";

/// Restarts under `classify`, requires the restart error, and returns the denial's diagnostics
/// after checking that the denial receipt is the only change to the root.
pub(in super::super) fn denied_diagnostics(root: &std::path::Path) -> String {
    let before = super::super::support::snapshots::root_files(root);
    let error =
        super::super::halt::unclean::restart(root, super::super::super::vocabulary::requests::UncleanRestart::Classify)
            .expect_err("classification denies");
    let crate::failures::Failure::InvalidHarness(error) = error else {
        panic!("restart denial keeps its failure class: {error}");
    };
    assert!(error.starts_with(RESTART_DENIED), "{error}");
    let mut after = super::super::support::snapshots::root_files(root);
    let denial = after
        .remove(std::path::Path::new(super::super::super::vocabulary::settings::UNCLEAN_RUN_DENIAL_FILE))
        .expect("denial receipt written");
    assert_eq!(after, before, "a denied classification changes only its denial receipt");
    let value = crate::codec::parse_text(&String::from_utf8(denial).expect("utf-8")).expect("denial");
    let denial_ref = crate::codec::canonical_hash(&value).expect("denial ref");
    assert!(error.contains(&denial_ref), "the restart error names the denial receipt");
    let fields = value.collect_simple_record("node-unclean-run-classification-v1", Some(9)).expect("denial record");
    assert_eq!(
        super::super::super::records::fields::record_string(&fields[1], "decision").expect("decision"),
        "denied-unclean-stop"
    );
    assert!(!root.join(super::super::super::vocabulary::settings::SHUTDOWN_FILE).exists());
    super::super::super::records::fields::record_strings(&fields[7], "diagnostics")
        .expect("denial diagnostics")
        .join("\n")
}

fn state_root(root: &std::path::Path) -> crate::node_state::DirectoryRoot {
    crate::node_state::DirectoryRoot::open_existing(root).expect("node capability")
}

#[test]
fn classify_denies_a_pending_control_request() {
    // r[verify molten.node.unclean_run_classification]
    let root = super::super::halt::unclean::interrupted_root("node-unclean-pending");
    let status = super::super::super::lifecycle::running::status_request().expect("status request");
    super::super::super::lifecycle::submission::submit_control_request(
        &super::super::super::vocabulary::requests::ControlSubmitInput {
            state_root: &root,
            request_value: &status.value,
        },
    )
    .expect("submit status");
    assert!(denied_diagnostics(&root).contains("pending control requests"));
}

#[test]
fn classify_denies_an_open_job() {
    // r[verify molten.node.unclean_run_classification]
    let root = super::super::halt::unclean::interrupted_root("node-unclean-open-job");
    let startup = super::super::super::store::leases::current_startup_receipt(&state_root(&root)).expect("startup");
    let open_job_refs = vec![
        super::super::super::store::storage::local_ref("node-job", crate::codec::FieldLabel("open")).expect("job ref"),
    ];
    let health = crate::kernel::node_health_receipt_value(&crate::kernel::HealthReceiptValueInput {
        decision: "pass",
        startup_receipt_ref: &startup.receipt_ref,
        shutdown_receipt_ref: None,
        adapter_receipts: &startup.adapters,
        index_receipt_refs: &super::super::super::store::storage::index_receipt_refs(&root).expect("index refs"),
        head_refs: std::slice::from_ref(&startup.receipt_ref),
        open_job_refs: &open_job_refs,
        replay_is_eligible: false,
        diagnostics: &[],
    })
    .expect("health with an open job");
    let path =
        super::super::super::store::storage::fixed_node_path(super::super::super::vocabulary::settings::HEALTH_FILE)
            .expect("health path");
    super::super::super::store::storage::write_preserves(&state_root(&root), &path, &health).expect("write health");
    assert!(denied_diagnostics(&root).contains("records open jobs"));
}

#[test]
fn classify_denies_an_adapter_with_unknown_effects() {
    // r[verify molten.node.unclean_run_classification]
    let root = super::super::halt::unclean::interrupted_root("node-unclean-hosting");
    std::fs::write(root.join(super::super::super::vocabulary::settings::NATIVE_HOSTING_SELECTOR), b"selected")
        .expect("select native hosting");
    assert!(denied_diagnostics(&root).contains("adapter services has crash class unknown"));
}

#[test]
fn classify_denies_a_startup_current_run_mismatch() {
    // r[verify molten.node.unclean_run_classification]
    let root = super::super::halt::unclean::interrupted_root("node-unclean-mismatch");
    let state_root_ref = super::super::super::store::storage::state_root_profile_ref(&root).expect("state root ref");
    let other_startup =
        super::super::super::store::storage::local_ref("node-startup", crate::codec::FieldLabel("another run"))
            .expect("startup ref");
    let binding = crate::kernel::node_run_binding_value(&crate::kernel::NodeRunBindingValueInput {
        state_root_ref: &state_root_ref,
        startup_receipt_ref: &other_startup,
        previous_run_ref: None,
    })
    .expect("foreign binding");
    let path =
        super::super::super::store::storage::fixed_node_path(super::super::super::store::tracking::CURRENT_RUN_FILE)
            .expect("run path");
    super::super::super::store::storage::write_preserves(&state_root(&root), &path, &binding)
        .expect("write foreign binding");
    assert!(denied_diagnostics(&root).contains("startup-run-bound"));
}

#[test]
fn classify_denies_a_tampered_startup() {
    // r[verify molten.node.unclean_run_classification]
    let root = super::super::halt::unclean::interrupted_root("node-unclean-tampered");
    let path = root.join(super::super::super::vocabulary::settings::STARTUP_FILE);
    let text = std::fs::read_to_string(&path).expect("startup text");
    assert!(text.contains("<decision \"pass\">"));
    std::fs::write(&path, text.replacen("<decision \"pass\">", "<decision \"deny\">", 1)).expect("tamper startup");
    assert!(denied_diagnostics(&root).contains("startup-run-bound"));
}

#[test]
fn classify_denies_a_service_lock_bound_to_another_startup() {
    // r[verify molten.node.unclean_run_classification]
    let root = super::super::halt::unclean::interrupted_root("node-unclean-foreign-lock");
    let other_startup =
        super::super::super::store::storage::local_ref("node-startup", crate::codec::FieldLabel("another run"))
            .expect("startup ref");
    super::super::halt::unclean::write_killed_service_lock(&root, Some(&other_startup), false);
    let diagnostics = denied_diagnostics(&root);
    assert!(diagnostics.contains("service-lock-bound: control-service lock binds another startup"));
    assert!(!diagnostics.contains("torn node-state record"), "a conflicting value is not torn: {diagnostics}");
    assert!(
        root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists(),
        "a denial keeps the lock"
    );
}

#[test]
fn classify_denies_a_malformed_service_lock() {
    // r[verify molten.node.unclean_run_classification]
    let root = super::super::halt::unclean::interrupted_root("node-unclean-malformed-lock");
    std::fs::write(
        root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE),
        b"<node-control-service-lock-v1",
    )
    .expect("write malformed lock");
    let diagnostics = denied_diagnostics(&root);
    let torn = "torn node-state record control/service/service.lock.preserves: undecodable (29 bytes)";
    assert!(diagnostics.contains(&format!("service-lock-bound: preserves error: {torn}")), "{diagnostics}");
    assert!(
        root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists(),
        "a denial keeps the lock"
    );
}

#[test]
fn classify_denies_when_the_interrupted_run_recorded_native_hosting() {
    // r[verify molten.node.unclean_run_classification]
    let root = super::super::halt::unclean::interrupted_root("node-unclean-recorded-hosting");
    super::super::halt::unclean::write_killed_service_lock(&root, None, true);
    assert!(!root.join(super::super::super::vocabulary::settings::NATIVE_HOSTING_SELECTOR).exists());
    assert!(denied_diagnostics(&root).contains("adapter services has crash class unknown"));
}

#[test]
fn deny_mode_keeps_the_restart_refusal_and_writes_nothing() {
    // r[verify molten.node.unclean_run_classification]
    let root = super::super::halt::unclean::interrupted_root("node-unclean-deny");
    let before = super::super::support::snapshots::root_files(&root);
    let error =
        super::super::halt::unclean::restart(&root, super::super::super::vocabulary::requests::UncleanRestart::Deny)
            .expect_err("deny refuses");
    assert_eq!(error, crate::failures::Failure::InvalidHarness(RESTART_DENIED.to_string()));
    assert_eq!(super::super::support::snapshots::root_files(&root), before);
}
