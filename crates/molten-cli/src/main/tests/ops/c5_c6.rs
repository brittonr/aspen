fn b3(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
#[test]
fn readonly_cli_status_succeeds_against_chmod_0555_state_root_with_zero_writes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = molten_node_host::node_state::DirectoryRoot::open(dir.path()).expect("open root");
    let receipts = root.receipts().expect("receipts ns");
    receipts
        .write(&molten_node_host::node_state::RelativePath::parse("startup.preserves").expect("path"), b"startup")
        .expect("write startup");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).expect("chmod 0555");
    }

    let status = crate::inspect_node_status_readonly(dir.path()).expect("read-only status");
    assert_eq!(status.lifecycle, "running");
    assert!(status.has_startup_receipt);
    assert!(!status.has_shutdown_receipt);
    assert_eq!(status.present_namespaces, vec![String::from("receipts")]);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).expect("restore 0755");
    }
}

// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]
#[test]
fn cli_trace_capture_and_debug_enforce_scope_empty_root_and_first_divergence() {
    let work = tempfile::tempdir().expect("work dir");
    let empty_root = tempfile::tempdir().expect("empty root");
    let fence = molten_node_host::observability::ObserveGrantFence::new(1);

    let mut start = std::collections::BTreeMap::new();
    start.insert(String::from("k"), b"v0".to_vec());
    let closure =
        molten_node_host::observability::make_complete_capsule_closure(b3(1), start, vec![b3(2)], vec![b3(3)], vec![
            b3(4),
        ]);
    let mut recorder = molten_node_host::observability::FlightRecorder::new(
        8,
        closure.clone(),
        molten_core::fabric_observability::RedactionPolicy::strict_default(),
    );
    let mut after = std::collections::BTreeMap::new();
    after.insert(String::from("k"), b"v1".to_vec());
    recorder.record_turn(molten_core::fabric_observability::CapsuleTurnRecord {
        turn_index: 0,
        turn_ref: b3(10),
        actor: String::from("actor:demo"),
        actor_incarnation_id: Some(String::from("inc-0")),
        actor_generation: Some(1),
        cause_kind: String::from("external"),
        causal_parent_ref: Some(b3(11)),
        before_state_root: b3(1),
        after_state_root: b3(12),
        state_entries_after: after,
        effects: vec![molten_node_host::observability::make_capsule_effect(
            0,
            "kv-put",
            b"k=v1".to_vec(),
            b"ok".to_vec(),
            false,
        )],
    });

    // DiagnosticOnly scope denied ReplayComplete fail-closed.
    let diag_grant = molten_node_host::observability::ObserveGrant {
        grant_id: String::from("g-diag"),
        scope: String::from(molten_node_host::observability::SCOPE_TRACE_CAPTURE_DIAGNOSTIC),
        generation: 1,
        expires_at_ms: 50_000,
    };
    let denied_path = work.path().join("denied.capsule");
    assert!(
        crate::seal_recorder_capsule_to_file(
            &recorder,
            &molten_node_host::observability::CapsuleCaptureRequest {
                capsule_id: "cap-denied",
                requested_kind: molten_core::fabric_observability::CapsuleKind::ReplayComplete,
                grant: &diag_grant,
                now_ms: 1_000,
            },
            &fence,
            &denied_path,
        )
        .is_err()
    );
    assert!(!denied_path.exists());

    // DiagnosticRedacted seals for DiagnosticOnly, but trace debug denies exact replay fail-closed.
    let diag_path = work.path().join("diag.capsule");
    let _ = crate::seal_recorder_capsule_to_file(
        &recorder,
        &molten_node_host::observability::CapsuleCaptureRequest {
            capsule_id: "cap-diag",
            requested_kind: molten_core::fabric_observability::CapsuleKind::DiagnosticRedacted,
            grant: &diag_grant,
            now_ms: 1_000,
        },
        &fence,
        &diag_path,
    )
    .expect("seal diag");
    assert!(crate::run_trace_debug_file(&diag_path, empty_root.path(), None, None).is_err());

    // ReplayComplete seals and replays offline in empty_root with network disabled.
    let replay_grant = molten_node_host::observability::ObserveGrant {
        grant_id: String::from("g-replay"),
        scope: String::from(molten_node_host::observability::SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE),
        generation: 1,
        expires_at_ms: 50_000,
    };
    let replay_path = work.path().join("replay.capsule");
    let _ = crate::seal_recorder_capsule_to_file(
        &recorder,
        &molten_node_host::observability::CapsuleCaptureRequest {
            capsule_id: "cap-replay",
            requested_kind: molten_core::fabric_observability::CapsuleKind::ReplayComplete,
            grant: &replay_grant,
            now_ms: 1_000,
        },
        &fence,
        &replay_path,
    )
    .expect("seal replay");

    // Build a diverging candidate capsule to assert first_divergence reporting.
    let mut diverged_recorder = molten_node_host::observability::FlightRecorder::new(
        8,
        closure,
        molten_core::fabric_observability::RedactionPolicy::strict_default(),
    );
    let mut after_bad = std::collections::BTreeMap::new();
    after_bad.insert(String::from("k"), b"v999".to_vec());
    diverged_recorder.record_turn(molten_core::fabric_observability::CapsuleTurnRecord {
        turn_index: 0,
        turn_ref: b3(10),
        actor: String::from("actor:demo"),
        actor_incarnation_id: Some(String::from("inc-0")),
        actor_generation: Some(1),
        cause_kind: String::from("external"),
        causal_parent_ref: Some(b3(11)),
        before_state_root: b3(1),
        after_state_root: b3(99),
        state_entries_after: after_bad,
        effects: vec![molten_node_host::observability::make_capsule_effect(
            0,
            "kv-put",
            b"k=v1".to_vec(),
            b"ok".to_vec(),
            false,
        )],
    });
    let candidate_path = work.path().join("candidate.capsule");
    let _ = crate::seal_recorder_capsule_to_file(
        &diverged_recorder,
        &molten_node_host::observability::CapsuleCaptureRequest {
            capsule_id: "cap-cand",
            requested_kind: molten_core::fabric_observability::CapsuleKind::ReplayComplete,
            grant: &replay_grant,
            now_ms: 1_000,
        },
        &fence,
        &candidate_path,
    )
    .expect("seal candidate");

    let report = crate::run_trace_debug_file(&replay_path, empty_root.path(), Some(1), Some(&candidate_path))
        .expect("trace debug");
    assert!(report.is_network_disabled);
    assert_eq!(report.cursor, 1);
    assert_eq!(report.diff_entry_count, 1);
    assert_eq!(report.first_divergence_turn, Some(0));
    assert_eq!(report.first_divergence_key.as_deref(), Some("k"));
    assert!(
        std::fs::read_dir(empty_root.path()).expect("read empty root").next().is_none(),
        "offline trace debug must never write into empty_state_root"
    );
}

// r[verify molten.fabric_observability.live_telemetry_and_causal_propagation]
#[test]
fn cli_verify_net_enforces_explicit_unicast_bind() {
    let ok = crate::verify_network_bind("127.0.0.1:9191".parse().expect("addr")).expect("unicast");
    assert!(ok.is_loopback);
    assert!(ok.is_unicast);
    assert!(crate::verify_network_bind("0.0.0.0:9191".parse().expect("addr")).is_err());
    assert!(crate::verify_network_bind("127.0.0.1:0".parse().expect("addr")).is_err());
}
