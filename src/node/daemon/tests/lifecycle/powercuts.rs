//! Power cuts during the publication of the records a later start reads: the previous whole record
//! survives and the next start classifies the previous run, the locks keep excluding a second run,
//! and a record an older in-place writer left empty is still denied, by name.

const STARTUP_LEAF: &str = "startup-receipt.preserves";
const SERVICE_LOCK_LEAF: &str = "service.lock.preserves";
const HEALTH_LEAF: &str = "health-receipt.preserves";

/// Clears this thread's publication seams when dropped, also when an assertion fails.
struct Seams;

impl Seams {
    /// Fails every staged publication of `leaf` after its stage is synchronized and before it is
    /// committed, where a power cut leaves the in-place writer's record already truncated.
    fn cut_at(leaf: &'static str) -> Self {
        molten_node_host::node_state::publication_seam::set_interrupt(move |name| name == leaf);
        Self
    }
}

impl Drop for Seams {
    fn drop(&mut self) {
        molten_node_host::node_state::publication_seam::clear_interrupt();
        molten_node_host::node_state::publication_seam::clear_before_lock();
    }
}

fn classify(root: &std::path::Path) -> crate::failures::Result<super::super::super::vocabulary::outcomes::Run> {
    super::super::shutdown::unclean::restart(root, super::super::super::vocabulary::requests::UncleanRestart::Classify)
}

fn serve(root: &std::path::Path) -> crate::failures::Result<super::super::super::vocabulary::outcomes::ControlServe> {
    super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(
            root,
            2,
            super::super::super::vocabulary::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        ),
        &super::super::support::clock::ManualWait::new(),
    )
}

fn stage_names(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("state directory")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".stage."))
        .collect()
}

fn assert_cut(error: &crate::failures::Failure, leaf: &str) {
    assert!(error.to_string().contains(&format!("{leaf} interrupted before commit")), "{error}");
}

#[test]
fn a_power_cut_during_the_startup_publication_keeps_the_previous_run_classifiable() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::shutdown::unclean::interrupted_root("node-powercut-startup");
    let startup = root.join(super::super::super::vocabulary::settings::STARTUP_FILE);
    let previous = std::fs::read(&startup).expect("previous startup");
    {
        let _cut = Seams::cut_at(STARTUP_LEAF);
        assert_cut(&classify(&root).expect_err("the power cut interrupts the start"), STARTUP_LEAF);
    }
    assert_eq!(std::fs::read(&startup).expect("startup after the cut"), previous, "the previous record is whole");
    assert_eq!(stage_names(&root).len(), 1, "the cut leaves only its synchronized stage");

    let run = classify(&root).expect("the next start classifies the previous run");
    assert!(run.unclean_classification_ref.is_some());
    assert!(stage_names(&root).is_empty(), "the next publication sweeps the interrupted stage");
}

#[test]
fn a_power_cut_during_the_service_lock_publication_leaves_no_lock() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::shutdown::unclean::interrupted_root("node-powercut-service-lock");
    {
        let _cut = Seams::cut_at(SERVICE_LOCK_LEAF);
        assert_cut(&serve(&root).expect_err("the power cut interrupts the serve start"), SERVICE_LOCK_LEAF);
    }
    assert!(
        !root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists(),
        "absent, not empty"
    );

    let run = classify(&root).expect("the next start classifies the previous run");
    assert!(run.unclean_classification_ref.is_some());
}

fn status(root: &std::path::Path) -> crate::failures::Result<super::super::super::vocabulary::outcomes::Status> {
    super::super::super::lifecycle::running::status_local(&super::super::super::vocabulary::requests::StatusInput {
        state_root: root,
    })
}

#[test]
fn a_power_cut_during_the_status_health_publication_keeps_the_previous_run_classifiable() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::shutdown::unclean::interrupted_root("node-powercut-status-health");
    status(&root).expect("a status observation before the cut");
    let health = root.join(super::super::super::vocabulary::settings::HEALTH_FILE);
    let previous = std::fs::read(&health).expect("previous health");
    {
        let _cut = Seams::cut_at(HEALTH_LEAF);
        assert_cut(&status(&root).expect_err("the power cut interrupts the status"), HEALTH_LEAF);
    }
    assert_eq!(std::fs::read(&health).expect("health after the cut"), previous, "the previous record is whole");
    assert_eq!(stage_names(&root).len(), 1, "the cut leaves only its synchronized stage");

    let run = classify(&root).expect("the next start classifies the previous run");
    assert!(run.unclean_classification_ref.is_some());
}

#[cfg(unix)]
fn effective_uid() -> u32 {
    std::fs::read_to_string("/proc/self/status")
        .expect("process status")
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|uids| uids.split_whitespace().nth(1))
        .expect("effective UID")
        .parse()
        .expect("numeric UID")
}

#[cfg(unix)]
#[test]
fn status_on_a_read_only_root_still_reports_the_typed_health_open_denial() {
    // r[verify molten.testing.nixos_vm_fault_injection.storage_state_faults]
    use std::os::unix::fs::PermissionsExt;
    let root = super::super::shutdown::unclean::interrupted_root("node-status-read-only-root");
    let before = super::super::support::snapshots::root_files(&root);
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o500)).expect("deny directory writes");
    let result = status(&root);
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).expect("restore test-owned root");
    if effective_uid() == 0 && result.is_ok() {
        // Root may bypass mode bits; that path is not an observed denial.
        return;
    }
    assert!(
        matches!(
            &result,
            Err(crate::failures::Failure::NodeStatusHealthOpenDenied { path, errno: 13, .. })
                if path == super::super::super::vocabulary::settings::HEALTH_FILE
        ),
        "{:?}",
        result.as_ref().err()
    );
    assert_eq!(
        super::super::support::snapshots::root_files(&root),
        before,
        "the denied publication created nothing"
    );
    assert!(stage_names(&root).is_empty());
}

#[test]
fn a_second_start_is_still_denied_while_the_first_run_has_no_shutdown_receipt() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::shutdown::unclean::interrupted_root("node-powercut-node-lock-held");
    let before = super::super::support::snapshots::root_files(&root);
    let error = super::super::shutdown::unclean::restart(
        &root,
        super::super::super::vocabulary::requests::UncleanRestart::Deny,
    )
    .expect_err("denied");
    assert_eq!(error, super::super::super::lifecycle::recovery::unclean_restart_denial());
    assert_eq!(
        super::super::support::snapshots::root_files(&root),
        before,
        "the first run's lock and every record are unchanged"
    );
}

#[test]
fn a_second_serve_is_still_denied_while_the_first_holds_the_service_lock() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::shutdown::unclean::interrupted_root("node-powercut-service-lock-held");
    super::super::shutdown::unclean::write_killed_service_lock(&root, None, false);
    let lock = root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE);
    let held = std::fs::read(&lock).expect("held lock");
    let denied = serve(&root).expect("a denied serve run");
    assert_eq!(denied.decision, "deny");
    assert_eq!(denied.ticks, 0);
    assert_eq!(std::fs::read(&lock).expect("lock after the denial"), held);
}

#[test]
fn the_service_lock_publication_never_replaces_a_lock_created_before_its_check() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::shutdown::unclean::interrupted_root("node-powercut-service-lock-race");
    let lock = root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE);
    let racer = lock.clone();
    let _seams = Seams;
    // Another serve run creates its lock after this run's absence check, before this run commits.
    molten_node_host::node_state::publication_seam::set_before_lock(move |name| {
        if name.ends_with(".service.lock.preserves.lock") && !racer.exists() {
            std::fs::write(&racer, b"<another-serve-run>").expect("concurrent lock");
        }
    });
    let error = serve(&root).expect_err("the publication refuses to replace the lock");
    assert!(error.to_string().contains("already exists"), "{error}");
    assert_eq!(std::fs::read(&lock).expect("the other run's lock"), b"<another-serve-run>");
    assert!(stage_names(&root.join("control/service")).is_empty(), "the refused stage is removed");
}

#[test]
fn the_service_lock_publication_never_replaces_a_lock_created_at_its_commit() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::shutdown::unclean::interrupted_root("node-powercut-service-lock-commit-race");
    let lock = root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE);
    let racer = lock.clone();
    let _seams = Seams;
    // Another serve run creates its lock after this run synchronized its stage, before the link.
    molten_node_host::node_state::publication_seam::set_interrupt(move |name| {
        if name == SERVICE_LOCK_LEAF {
            std::fs::write(&racer, b"<another-serve-run>").expect("concurrent lock");
        }
        false
    });
    let error = serve(&root).expect_err("the link refuses to replace the lock");
    assert!(error.to_string().contains("service.lock.preserves already exists"), "{error}");
    assert_eq!(std::fs::read(&lock).expect("the other run's lock"), b"<another-serve-run>");
    assert!(stage_names(&root.join("control/service")).is_empty(), "the refused stage is removed");
}

#[test]
fn classify_names_a_zero_length_node_lock_as_torn() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::shutdown::unclean::interrupted_root("node-torn-node-lock");
    std::fs::write(root.join(super::super::super::vocabulary::settings::CONTROL_LOCK_FILE), b"")
        .expect("tear the node lock");
    let diagnostics = super::super::shutdown::unrecovered::denied_diagnostics(&root);
    let torn = "torn node-state record control/node.lock.preserves: empty (0 bytes)";
    assert!(diagnostics.contains(&format!("startup-run-bound: preserves error: {torn}")), "{diagnostics}");
    assert!(!diagnostics.contains("Unexpected(Eof)"), "{diagnostics}");
}

#[test]
fn classify_names_a_zero_length_startup_as_torn() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::shutdown::unclean::interrupted_root("node-torn-startup");
    std::fs::write(root.join(super::super::super::vocabulary::settings::STARTUP_FILE), b"").expect("tear the startup");
    let diagnostics = super::super::shutdown::unrecovered::denied_diagnostics(&root);
    let torn = "torn node-state record startup-receipt.preserves: empty (0 bytes)";
    assert!(
        diagnostics.contains(&format!("previous startup receipt unreadable: preserves error: {torn}")),
        "{diagnostics}"
    );
}

#[test]
fn classify_names_a_zero_length_service_lock_as_torn() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::shutdown::unclean::interrupted_root("node-torn-service-lock");
    std::fs::write(root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE), b"")
        .expect("tear the lock");
    let diagnostics = super::super::shutdown::unrecovered::denied_diagnostics(&root);
    let torn = "torn node-state record control/service/service.lock.preserves: empty (0 bytes)";
    assert!(diagnostics.contains(&format!("service-lock-bound: preserves error: {torn}")), "{diagnostics}");
    assert!(
        diagnostics.contains(&format!("adapter-crash-classes-known: preserves error: {torn}")),
        "{diagnostics}"
    );
    assert!(
        root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists(),
        "a denial keeps the lock"
    );
}
