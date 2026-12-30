//! Positive and planted negative verification for `--unclean-restart classify-v2` WAL intent
//! reconciliation, `Uncertain` interrupted-effect projection, fail-closed quarantine, and
//! byte-identical preservation of legacy `deny` and `classify` v1 contracts.

// r[verify molten.node.unclean_run_classification_v2]

const CLASSIFICATION_V2: &str = "node-unclean-run-classification-v2";
const RESTART_DENIED: &str = "node daemon restart denied: previous startup has no clean shutdown receipt";

fn state_root(root: &std::path::Path) -> crate::node_state::DirectoryRoot {
    crate::node_state::DirectoryRoot::open_existing(root).expect("node capability")
}

fn health(root: &std::path::Path) -> crate::kernel::NodeHealthReceipt {
    let bytes = std::fs::read_to_string(root.join(super::super::super::vocabulary::settings::HEALTH_FILE))
        .expect("health bytes");
    crate::kernel::parse_node_health_receipt(&crate::codec::parse_text(&bytes).expect("health text"))
        .expect("health receipt")
}

fn assert_classify_v2_quarantined(root: &std::path::Path) -> String {
    let before = super::super::support::snapshots::root_files(root);
    let error = super::super::halt::unclean::restart(
        root,
        super::super::super::vocabulary::requests::UncleanRestartMode::ClassifyV2,
    )
    .expect_err("classify-v2 must quarantine fail closed");
    let crate::failures::Failure::InvalidHarness(message) = error else {
        panic!("expected InvalidHarness failure, got {error}");
    };
    assert!(message.starts_with(RESTART_DENIED), "{message}");
    assert!(message.contains("unclean-run classification-v2 quarantined"), "{message}");
    assert!(message.contains("quarantine=blake3:"), "{message}");

    let mut after = super::super::support::snapshots::root_files(root);
    let denial_bytes = after
        .remove(std::path::Path::new(super::super::super::vocabulary::settings::UNCLEAN_RUN_DENIAL_FILE))
        .expect("denial receipt written on quarantine");
    assert_eq!(after, before, "quarantine must write ONLY the denial receipt and retain any service lock");
    assert!(!root.join(super::super::super::vocabulary::settings::SHUTDOWN_FILE).exists());

    let value = crate::codec::parse_text(&String::from_utf8(denial_bytes).expect("utf-8")).expect("parse denial");
    let fields = value.collect_simple_record(CLASSIFICATION_V2, Some(12)).expect("v2 classification record");
    assert_eq!(
        super::super::super::records::fields::record_string(&fields[1], "decision").expect("decision"),
        "quarantined-unclean-stop"
    );
    let quarantine_ref = super::super::super::records::fields::record_optional_string(&fields[9], "quarantine")
        .expect("quarantine field");
    assert!(quarantine_ref.as_deref().is_some_and(|r| r.starts_with("blake3:")));
    assert!(message.contains(quarantine_ref.as_deref().expect("quarantine ref")));
    super::super::super::records::fields::record_strings(&fields[10], "diagnostics")
        .expect("diagnostics")
        .join("\n")
}

#[test]
fn classify_v2_reconciles_committed_wal_intents_and_projects_uncertain_external_effect() {
    // r[verify molten.node.unclean_run_classification_v2]
    assert_eq!(
        super::super::super::vocabulary::requests::UncleanRestartMode::parse_cli_mode("classify-v2")
            .expect("parse classify-v2"),
        super::super::super::vocabulary::requests::UncleanRestartMode::ClassifyV2
    );
    assert_eq!(
        super::super::super::vocabulary::requests::UncleanRestartMode::ClassifyV2.as_cli_str(),
        "classify-v2"
    );

    let root = super::super::halt::unclean::interrupted_root("node-unclean-v2-recover");
    let lock_ref = super::super::halt::unclean::write_killed_service_lock(&root, None, false);
    let cap_root = state_root(&root);
    let startup = super::super::super::store::leases::current_startup_receipt(&cap_root).expect("startup");

    // Persist cleanly checksummed committed local intents + one interrupted pre-effect external intent.
    let meta_ref = super::super::super::lifecycle::journal::write_wal_intent_with_root(
        &cap_root,
        &super::super::super::lifecycle::journal::WalIntentRecord {
            intent_id: "intent-01-meta".to_owned(),
            domain: super::super::super::lifecycle::journal::WalIntentDomain::NodeMetadata,
            state: super::super::super::lifecycle::journal::WalIntentState::CommittedLocal,
            startup_receipt_ref: startup.receipt_ref.clone(),
            payload_ref: super::super::super::store::storage::local_ref("wal-meta", "v1").expect("meta payload"),
            completion_receipt_ref: None,
        },
    )
    .expect("write metadata intent");
    let raft_ref = super::super::super::lifecycle::journal::write_wal_intent_with_root(
        &cap_root,
        &super::super::super::lifecycle::journal::WalIntentRecord {
            intent_id: "intent-02-raft".to_owned(),
            domain: super::super::super::lifecycle::journal::WalIntentDomain::RaftLogHardState,
            state: super::super::super::lifecycle::journal::WalIntentState::CommittedLocal,
            startup_receipt_ref: startup.receipt_ref.clone(),
            payload_ref: super::super::super::store::storage::local_ref("wal-raft", "term-4").expect("raft payload"),
            completion_receipt_ref: None,
        },
    )
    .expect("write raft intent");
    let ds_ref = super::super::super::lifecycle::journal::write_wal_intent_with_root(
        &cap_root,
        &super::super::super::lifecycle::journal::WalIntentRecord {
            intent_id: "intent-03-dataspace".to_owned(),
            domain: super::super::super::lifecycle::journal::WalIntentDomain::LocalDataspaceCheckpoint,
            state: super::super::super::lifecycle::journal::WalIntentState::CommittedLocal,
            startup_receipt_ref: startup.receipt_ref.clone(),
            payload_ref: super::super::super::store::storage::local_ref("wal-ds", "cp-9").expect("ds payload"),
            completion_receipt_ref: None,
        },
    )
    .expect("write dataspace intent");
    let ext_payload = super::super::super::store::storage::local_ref("ext-rpc", "call-77").expect("ext payload");
    let ext_pending_ref = super::super::super::lifecycle::journal::write_wal_intent_with_root(
        &cap_root,
        &super::super::super::lifecycle::journal::WalIntentRecord {
            intent_id: "intent-04-external-pending".to_owned(),
            domain: super::super::super::lifecycle::journal::WalIntentDomain::ExternalEffect,
            state: super::super::super::lifecycle::journal::WalIntentState::PreEffectPending,
            startup_receipt_ref: startup.receipt_ref.clone(),
            payload_ref: ext_payload.clone(),
            completion_receipt_ref: None,
        },
    )
    .expect("write pending external intent");

    let run = super::super::halt::unclean::restart(
        &root,
        super::super::super::vocabulary::requests::UncleanRestartMode::ClassifyV2,
    )
    .expect("classify-v2 recovery succeeds");
    let classification_ref = run.unclean_classification_ref.clone().expect("classification v2 ref");

    let imported = super::super::super::store::storage::read_ledger_artifact(&root, &classification_ref)
        .expect("imported v2 receipt");
    let fields = imported.collect_simple_record(CLASSIFICATION_V2, Some(12)).expect("v2 record");
    assert_eq!(
        super::super::super::records::fields::record_string(&fields[1], "decision").expect("decision"),
        "recovered-after-unclean-stop"
    );
    let reconciled = super::super::super::records::fields::record_strings(&fields[7], "reconciled-intents")
        .expect("reconciled intents");
    assert_eq!(reconciled, vec![meta_ref, raft_ref, ds_ref]);

    let text = crate::codec::to_text(&imported).expect("v2 text");
    assert!(text.contains(&lock_ref), "service lock recorded as evidence");
    assert!(text.contains("intent-04-external-pending"), "interrupted effect named: {text}");
    assert!(text.contains(&ext_pending_ref), "interrupted intent ref bound: {text}");
    assert!(text.contains(&ext_payload), "interrupted payload ref bound: {text}");
    assert!(
        text.contains("\"Uncertain\""),
        "interrupted external effect strictly projected as Uncertain: {text}"
    );
    assert!(!reconciled.contains(&ext_pending_ref), "interrupted external effect MUST NOT be silently replayed");

    // Service lock retired; restart health is non-replay-eligible and bound to classification_ref; NO
    // shutdown receipt.
    assert!(!root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists());
    assert!(!root.join(super::super::super::vocabulary::settings::SHUTDOWN_FILE).exists());
    let restart_health = health(&root);
    assert_eq!(restart_health.decision, "pass");
    assert_eq!(restart_health.shutdown_receipt_ref, None);
    assert_eq!(restart_health.replay_status, "ineligible");
    assert!(restart_health.head_refs.contains(&classification_ref));
}

#[test]
fn classify_v2_quarantines_fail_closed_on_corrupt_or_mismatched_wal_stores() {
    // r[verify molten.node.unclean_run_classification_v2]
    // Case 1: Planted truncated/corrupt WAL intent frame.
    let corrupt_root = super::super::halt::unclean::interrupted_root("node-v2-corrupt-wal");
    super::super::halt::unclean::write_killed_service_lock(&corrupt_root, None, false);
    let wal_dir = corrupt_root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_WAL_INTENTS_DIR);
    std::fs::create_dir_all(&wal_dir).expect("wal dir");
    std::fs::write(wal_dir.join("broken.wal-intent.preserves"), b"<node-wal-intent-v1 \"truncated")
        .expect("corrupt wal");
    let diag = assert_classify_v2_quarantined(&corrupt_root);
    assert!(diag.contains("wal-intents-verified"), "{diag}");
    assert!(corrupt_root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists());

    // Case 2: Planted checksum mismatch on a WAL intent record.
    let checksum_root = super::super::halt::unclean::interrupted_root("node-v2-bad-checksum");
    super::super::halt::unclean::write_killed_service_lock(&checksum_root, None, false);
    let cap = state_root(&checksum_root);
    let startup = super::super::super::store::leases::current_startup_receipt(&cap).expect("startup");
    let orig_payload = super::super::super::store::storage::local_ref("wal-meta", "good").expect("good payload");
    let tampered_payload = super::super::super::store::storage::local_ref("wal-meta", "evil").expect("evil payload");
    super::super::super::lifecycle::journal::write_wal_intent_with_root(
        &cap,
        &super::super::super::lifecycle::journal::WalIntentRecord {
            intent_id: "intent-checksum".to_owned(),
            domain: super::super::super::lifecycle::journal::WalIntentDomain::NodeMetadata,
            state: super::super::super::lifecycle::journal::WalIntentState::CommittedLocal,
            startup_receipt_ref: startup.receipt_ref.clone(),
            payload_ref: orig_payload.clone(),
            completion_receipt_ref: None,
        },
    )
    .expect("write valid intent");
    let intent_file = checksum_root
        .join(super::super::super::vocabulary::settings::CONTROL_SERVICE_WAL_INTENTS_DIR)
        .join("intent-checksum.wal-intent.preserves");
    let raw = std::fs::read_to_string(&intent_file).expect("read intent");
    std::fs::write(&intent_file, raw.replacen(&orig_payload, &tampered_payload, 1)).expect("tamper payload");
    let diag = assert_classify_v2_quarantined(&checksum_root);
    assert!(diag.contains("checksum mismatch"), "{diag}");

    // Case 3: Planted corrupt/truncated Redb WAL file.
    let redb_root = super::super::halt::unclean::interrupted_root("node-v2-corrupt-redb");
    super::super::halt::unclean::write_killed_service_lock(&redb_root, None, false);
    std::fs::write(
        redb_root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_WAL_REDB_FILE),
        b"not-a-redb-store",
    )
    .expect("corrupt redb");
    let diag = assert_classify_v2_quarantined(&redb_root);
    assert!(diag.contains("Redb WAL store corrupt or truncated"), "{diag}");

    // Case 4: Planted startup/WAL mismatch + unknown adapter crash class.
    let mismatch_root = super::super::halt::unclean::interrupted_root("node-v2-startup-mismatch");
    super::super::halt::unclean::write_killed_service_lock(&mismatch_root, None, false);
    let cap_m = state_root(&mismatch_root);
    let foreign_startup =
        super::super::super::store::storage::local_ref("node-startup", "foreign").expect("foreign startup");
    super::super::super::lifecycle::journal::write_wal_intent_with_root(
        &cap_m,
        &super::super::super::lifecycle::journal::WalIntentRecord {
            intent_id: "intent-foreign".to_owned(),
            domain: super::super::super::lifecycle::journal::WalIntentDomain::RaftLogHardState,
            state: super::super::super::lifecycle::journal::WalIntentState::CommittedLocal,
            startup_receipt_ref: foreign_startup,
            payload_ref: super::super::super::store::storage::local_ref("wal-raft", "x").expect("payload"),
            completion_receipt_ref: None,
        },
    )
    .expect("write foreign intent");
    let diag = assert_classify_v2_quarantined(&mismatch_root);
    assert!(diag.contains("binds startup"), "{diag}");

    let hosting_root = super::super::halt::unclean::interrupted_root("node-v2-unknown-adapter");
    std::fs::write(hosting_root.join(super::super::super::vocabulary::settings::NATIVE_HOSTING_SELECTOR), b"selected")
        .expect("native hosting");
    let diag = assert_classify_v2_quarantined(&hosting_root);
    assert!(diag.contains("adapter services has crash class unknown"), "{diag}");
}

#[test]
fn legacy_deny_and_classify_v1_and_clean_restart_remain_untouched() {
    // r[verify molten.node.unclean_run_classification_v2]
    // Deny refuses unchanged with zero writes.
    let deny_root = super::super::halt::unclean::interrupted_root("node-v2-legacy-deny");
    let before = super::super::support::snapshots::root_files(&deny_root);
    let err = super::super::halt::unclean::restart(
        &deny_root,
        super::super::super::vocabulary::requests::UncleanRestart::Deny,
    )
    .expect_err("deny refuses");
    assert_eq!(err, super::super::super::lifecycle::recovery::unclean_restart_denial());
    assert_eq!(super::super::support::snapshots::root_files(&deny_root), before);

    // Legacy classify v1 still refuses on pending control work.
    let pending_root = super::super::halt::unclean::interrupted_root("node-v2-legacy-v1-pending");
    let status = super::super::super::lifecycle::running::status_request().expect("status");
    super::super::super::lifecycle::submission::submit_control_request(
        &super::super::super::vocabulary::requests::ControlSubmitInput {
            state_root: &pending_root,
            request_value: &status.value,
        },
    )
    .expect("submit status");
    assert!(super::super::halt::unrecovered::denied_diagnostics(&pending_root).contains("pending control requests"));

    // Clean restart after orderly stop binds shutdown receipt with NO classification written.
    let clean_root = super::super::halt::unclean::interrupted_root("node-v2-clean-restart");
    let stopped =
        super::super::super::lifecycle::stopping::stop_local_with_root(&state_root(&clean_root)).expect("clean stop");
    let run = super::super::halt::unclean::restart(
        &clean_root,
        super::super::super::vocabulary::requests::UncleanRestartMode::ClassifyV2,
    )
    .expect("clean restart");
    assert_eq!(run.unclean_classification_ref, None);
    assert_eq!(health(&clean_root).shutdown_receipt_ref.as_deref(), Some(stopped.shutdown_ref.as_str()));
}
