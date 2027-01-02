fn b3(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

fn build_single_turn_recorder(
    closure: molten_core::fabric_observability::CapsuleClosure,
    after_value: &[u8],
    after_root: String,
) -> molten_node_host::observability::FlightRecorder {
    assert!(!after_value.is_empty());
    assert!(!after_root.is_empty());
    let mut recorder = molten_node_host::observability::FlightRecorder::new(
        8,
        closure,
        molten_core::fabric_observability::RedactionPolicy::strict_default(),
    );
    let mut after = std::collections::BTreeMap::new();
    after.insert(String::from("k"), after_value.to_vec());
    recorder.record_turn(molten_core::fabric_observability::CapsuleTurnRecord {
        turn_index: 0,
        turn_ref: b3(10),
        actor: String::from("actor:demo"),
        actor_incarnation_id: Some(String::from("inc-0")),
        actor_generation: Some(1),
        cause_kind: String::from("external"),
        causal_parent_ref: Some(b3(11)),
        before_state_root: b3(1),
        after_state_root: after_root,
        state_entries_after: after,
        effects: vec![molten_node_host::observability::make_capsule_effect(
            0,
            "kv-put",
            b"k=v1".to_vec(),
            b"ok".to_vec(),
            molten_node_host::observability::EffectExportability::Exportable,
        )],
    });
    recorder
}

struct GrantSpec<'a> {
    grant_id: &'a str,
    scope: &'a str,
}

fn make_observe_grant(spec: GrantSpec<'_>) -> molten_node_host::observability::ObserveGrant {
    molten_node_host::observability::ObserveGrant {
        grant_id: String::from(spec.grant_id),
        scope: String::from(spec.scope),
        generation: 1,
        expires_at_ms: 50_000,
    }
}

fn capture_request<'a>(
    capsule_id: &'a str,
    requested_kind: molten_core::fabric_observability::CapsuleKind,
    grant: &'a molten_node_host::observability::ObserveGrant,
) -> molten_node_host::observability::CapsuleCaptureRequest<'a> {
    molten_node_host::observability::CapsuleCaptureRequest {
        capsule_id,
        requested_kind,
        grant,
        now_ms: 1_000,
    }
}

// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
#[test]
fn readonly_status_succeeds_against_chmod_0555_state_root_with_zero_writes() {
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

    let status = crate::monitor::inspect_node_status_readonly(dir.path()).expect("read-only status");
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

fn assert_diagnostic_scope_denials(
    recorder: &molten_node_host::observability::FlightRecorder,
    fence: &molten_node_host::observability::ObserveGrantFence,
    work_dir: &std::path::Path,
    empty_root: &std::path::Path,
) {
    let diag_grant = make_observe_grant(GrantSpec {
        grant_id: "g-diag",
        scope: molten_node_host::observability::SCOPE_TRACE_CAPTURE_DIAGNOSTIC,
    });
    let denied_path = work_dir.join("denied.capsule");
    let denied_req =
        capture_request("cap-denied", molten_core::fabric_observability::CapsuleKind::ReplayComplete, &diag_grant);
    assert!(crate::diagnostics::seal_recorder_capsule_to_file(recorder, &denied_req, fence, &denied_path).is_err());
    assert!(!denied_path.exists());

    let diag_path = work_dir.join("diag.capsule");
    let diag_req =
        capture_request("cap-diag", molten_core::fabric_observability::CapsuleKind::DiagnosticRedacted, &diag_grant);
    let _ =
        crate::diagnostics::seal_recorder_capsule_to_file(recorder, &diag_req, fence, &diag_path).expect("seal diag");
    assert!(crate::diagnostics::run_trace_debug_file(&diag_path, empty_root, None, None).is_err());
}

// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]
#[test]
fn trace_capture_and_debug_enforce_scope_empty_root_and_first_divergence() {
    let work = tempfile::tempdir().expect("work dir");
    let empty_root = tempfile::tempdir().expect("empty root");
    let fence = molten_node_host::observability::ObserveGrantFence::new(1);

    let mut start = std::collections::BTreeMap::new();
    start.insert(String::from("k"), b"v0".to_vec());
    let closure =
        molten_node_host::observability::make_complete_capsule_closure(b3(1), start, vec![b3(2)], vec![b3(3)], vec![
            b3(4),
        ]);
    let recorder = build_single_turn_recorder(closure.clone(), b"v1", b3(12));
    assert_diagnostic_scope_denials(&recorder, &fence, work.path(), empty_root.path());

    let replay_grant = make_observe_grant(GrantSpec {
        grant_id: "g-replay",
        scope: molten_node_host::observability::SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE,
    });
    let replay_path = work.path().join("replay.capsule");
    let replay_req =
        capture_request("cap-replay", molten_core::fabric_observability::CapsuleKind::ReplayComplete, &replay_grant);
    let _ = crate::diagnostics::seal_recorder_capsule_to_file(&recorder, &replay_req, &fence, &replay_path)
        .expect("seal replay");

    let diverged_recorder = build_single_turn_recorder(closure, b"v999", b3(99));
    let candidate_path = work.path().join("candidate.capsule");
    let candidate_req =
        capture_request("cap-cand", molten_core::fabric_observability::CapsuleKind::ReplayComplete, &replay_grant);
    let _ =
        crate::diagnostics::seal_recorder_capsule_to_file(&diverged_recorder, &candidate_req, &fence, &candidate_path)
            .expect("seal candidate");

    let report =
        crate::diagnostics::run_trace_debug_file(&replay_path, empty_root.path(), Some(1), Some(&candidate_path))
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
fn verify_net_enforces_explicit_unicast_bind() {
    let ok = crate::diagnostics::verify_network_bind("127.0.0.1:9191".parse().expect("addr")).expect("unicast");
    assert!(ok.is_loopback);
    assert!(ok.is_unicast);
    assert!(crate::diagnostics::verify_network_bind("0.0.0.0:9191".parse().expect("addr")).is_err());
    assert!(crate::diagnostics::verify_network_bind("127.0.0.1:0".parse().expect("addr")).is_err());
}
