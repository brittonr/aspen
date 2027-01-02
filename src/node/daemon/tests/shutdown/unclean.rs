//! Receipted recovery of a run that ended without a clean shutdown receipt.

pub(in super::super) fn interrupted_root(label: &str) -> std::path::PathBuf {
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: label,
        node_id: "node:unclean",
    });
    assert!(root.join(super::super::super::vocabulary::settings::STARTUP_FILE).exists());
    assert!(root.join(super::super::super::vocabulary::settings::CONTROL_LOCK_FILE).exists());
    assert!(!root.join(super::super::super::vocabulary::settings::SHUTDOWN_FILE).exists());
    root
}

pub(in super::super) fn restart(
    root: &std::path::Path,
    unclean_restart: super::super::super::vocabulary::requests::UncleanRestart,
) -> crate::failures::Result<super::super::super::vocabulary::outcomes::Run> {
    let state_root = crate::node_state::DirectoryRoot::open_existing(root).expect("node capability");
    super::super::super::lifecycle::running::run_local_fixture_with_restart_for_tests(&state_root, unclean_restart)
}

fn current_binding(root: &std::path::Path) -> crate::kernel::NodeRunBinding {
    let state_root = crate::node_state::DirectoryRoot::open_existing(root).expect("node capability");
    super::super::super::store::tracking::current_node_run_binding(&state_root).expect("current run binding")
}

fn health(root: &std::path::Path) -> crate::kernel::NodeHealthReceipt {
    let bytes = std::fs::read_to_string(root.join(super::super::super::vocabulary::settings::HEALTH_FILE))
        .expect("health bytes");
    crate::kernel::parse_node_health_receipt(&crate::codec::parse_text(&bytes).expect("health text"))
        .expect("health receipt")
}

const CLASSIFICATION: &str = "node-unclean-run-classification-v1";

fn classification_field(value: &preserves::IOValue, index: usize, tag: &str) -> String {
    let fields = value.collect_simple_record(CLASSIFICATION, Some(9)).expect("classification record");
    super::super::super::records::fields::record_string(&fields[index], tag).expect("classification field")
}

fn classification_binding(value: &preserves::IOValue, index: usize, tag: &str) -> Option<String> {
    let fields = value.collect_simple_record(CLASSIFICATION, Some(9)).expect("classification record");
    super::super::super::records::fields::record_optional_string(&fields[index], tag).expect("optional field")
}

/// Writes the service lock a killed serve run leaves, bound to `startup_ref` or the current
/// startup.
pub(in super::super) fn write_killed_service_lock(
    root: &std::path::Path,
    startup_ref: Option<&str>,
    is_native_hosting_selected: bool,
) -> String {
    let state_root = crate::node_state::DirectoryRoot::open(root).expect("node state root");
    let startup = super::super::super::store::leases::current_startup_receipt(&state_root).expect("startup");
    let service_run_ref =
        super::super::super::store::storage::local_ref("node-control-service-run", crate::codec::FieldLabel("killed"))
            .expect("run ref");
    debug_assert!(!service_run_ref.is_empty());
    let lock_value = super::super::super::stamping::services::service_lock_value(
        &super::super::super::stamping::services::ServiceLockValueInput {
            startup_receipt_ref: startup_ref.unwrap_or(&startup.receipt_ref),
            node_id: "node:unclean",
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            max_ticks: 3600,
            max_requests_per_tick: 16,
            service_run_ref: &service_run_ref,
            is_native_hosting_selected,
        },
    )
    .expect("service lock");
    super::super::super::store::storage::write_preserves(
        &state_root,
        &crate::node_state::RelativePath::parse(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE)
            .expect("lock path"),
        &lock_value,
    )
    .expect("write service lock");
    let lock_ref = crate::codec::canonical_hash(&lock_value).expect("service lock ref");
    debug_assert!(!lock_ref.is_empty());
    lock_ref
}

#[test]
fn classify_recovers_an_interrupted_run_without_writing_a_shutdown_receipt() {
    // r[verify molten.node.unclean_run_classification]
    let root = interrupted_root("node-unclean-recovered");
    let previous = current_binding(&root);
    let run = restart(&root, super::super::super::vocabulary::requests::UncleanRestart::Classify)
        .expect("classified restart");
    let classification_ref = run.unclean_classification_ref.clone().expect("classification ref");

    let value = super::super::super::store::storage::read_ledger_artifact(&root, &classification_ref)
        .expect("imported receipt");
    assert_eq!(classification_field(&value, 1, "decision"), "recovered-after-unclean-stop");
    assert_eq!(classification_binding(&value, 2, "startup"), Some(previous.startup_receipt_ref.clone()));
    assert_eq!(classification_binding(&value, 3, "run"), Some(previous.run_ref.clone()));
    let binding_ref = super::super::super::lifecycle::running::fixture_source_gate_for_tests()
        .expect("fixture gate")
        .binding_ref;
    assert_eq!(classification_field(&value, 4, "classifier"), binding_ref);
    let text = crate::codec::to_text(&value).expect("classification text");
    assert!(text.contains("\"services\" \"stateless\""), "{text}");
    assert!(text.contains("\"ledger\" \"durable-local\""), "{text}");

    let successor = current_binding(&root);
    assert_ne!(successor.run_ref, previous.run_ref);
    assert_eq!(successor.previous_run_ref.as_deref(), Some(previous.run_ref.as_str()));
    let restart_health = health(&root);
    assert_eq!(restart_health.decision, "pass");
    assert_eq!(restart_health.startup_receipt_ref, previous.startup_receipt_ref);
    assert_eq!(restart_health.shutdown_receipt_ref, None);
    assert!(restart_health.head_refs.contains(&classification_ref));
    assert!(
        !root.join(super::super::super::vocabulary::settings::SHUTDOWN_FILE).exists(),
        "classification is never a shutdown"
    );
    assert!(!root.join(super::super::super::store::tracking::CURRENT_RUN_CLASSIFICATION_FILE).exists());
    assert!(!root.join(super::super::super::vocabulary::settings::UNCLEAN_RUN_DENIAL_FILE).exists());
}

#[test]
fn classify_retires_the_lock_of_a_killed_serve_run() {
    // r[verify molten.node.unclean_run_classification]
    let root = interrupted_root("node-unclean-service-lock");
    let lock_ref = write_killed_service_lock(&root, None, false);
    let run = restart(&root, super::super::super::vocabulary::requests::UncleanRestart::Classify)
        .expect("classified restart");
    let value =
        super::super::super::store::storage::read_ledger_artifact(&root, &run.unclean_classification_ref.expect("ref"))
            .expect("imported receipt");
    let text = crate::codec::to_text(&value).expect("classification text");
    assert!(text.contains(&lock_ref), "the killed run's service lock is classified evidence");
    assert!(!root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists());

    let served = super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: 1,
            tick_interval_ms: super::super::super::vocabulary::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        }),
        &super::super::support::clock::ManualWait::new(),
    )
    .expect("serve after recovery");
    assert_eq!(served.decision, "pass", "the next serve run is not denied as a duplicate");
}

#[test]
fn restart_after_classification_and_clean_stop_is_ordinary() {
    // r[verify molten.node.unclean_run_classification]
    let root = interrupted_root("node-unclean-idempotent");
    restart(&root, super::super::super::vocabulary::requests::UncleanRestart::Classify).expect("classified restart");
    let state_root = crate::node_state::DirectoryRoot::open_existing(&root).expect("node capability");
    let stopped = super::super::super::lifecycle::stopping::stop_local_with_root(&state_root).expect("clean stop");
    let run =
        restart(&root, super::super::super::vocabulary::requests::UncleanRestart::Classify).expect("ordinary restart");
    assert_eq!(run.unclean_classification_ref, None);
    assert_eq!(health(&root).shutdown_receipt_ref.as_deref(), Some(stopped.shutdown_ref.as_str()));

    let state_root = crate::node_state::DirectoryRoot::open_existing(&root).expect("node capability");
    super::super::super::lifecycle::stopping::stop_local_with_root(&state_root).expect("second clean stop");
    let run = restart(&root, super::super::super::vocabulary::requests::UncleanRestart::Deny)
        .expect("deny mode restarts a clean stop");
    assert_eq!(run.unclean_classification_ref, None);
}
