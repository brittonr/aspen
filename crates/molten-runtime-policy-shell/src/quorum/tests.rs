//! Shell tests of the control registry: the text command screen, shell error wrappers, and Redb
//! persistence. Ledger, catalog, and MCP classification tests live in root `src/quorum_tests.rs`.

use super::*;

fn packed_text(source: &str) -> PackedValue {
    let value = molten_preserves_shell::parse_text(source).expect("parse text");
    molten_preserves_shell::packed_from_iovalue(&value).expect("packed value")
}

fn test_ref(label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record("raft-control-test-ref", vec![
        molten_preserves_core::build::string(label),
    ]))
}

fn temp_dir(label: &str) -> std::path::PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("molten-raft-control-{label}-{}-{id}", std::process::id()));
    if path.exists() {
        std::fs::remove_dir_all(&path).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&path).expect("create temp dir");
    path
}

fn envelope(runtime: &ControlRegistryRuntime, session: &str, sequence: u64, command: PackedValue) -> PackedValue {
    raft_command_envelope_value(&RaftCommandEnvelopeInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        client_session: session.to_owned(),
        sequence,
        command,
        authority_refs: vec![test_ref("authority")],
        policy_refs: runtime.manifest.policy_refs.clone(),
        resource_refs: runtime.manifest.resource_refs.clone(),
        evidence_refs: vec![test_ref("evidence")],
    })
    .expect("envelope")
}

#[test]
fn text_command_screen_flags_rendered_non_control_plane_payloads() {
    // The markers match anywhere in the rendering, so `comm` also flags `<unknown-command ...>`.
    let flagged = [
        "<actor-message-v1 \"hello\">",
        "<envelope {kind: \"gossip\"}>",
        "[docs 1]",
        "<unknown-command \"x\">",
    ];
    for source in flagged {
        assert!(TextCommandScreen.carries_non_control_plane_payload(&packed_text(source)), "{source}");
    }
    for source in ["<mystery-raft-payload-v1 \"malformed\">", "<set-policy \"x\">", "42"] {
        assert!(!TextCommandScreen.carries_non_control_plane_payload(&packed_text(source)), "{source}");
    }
}

#[test]
fn actor_messages_and_missing_authority_do_not_append() {
    let manifest = control_registry_fixture_manifest_value().expect("manifest");
    let mut runtime = new_control_registry_runtime(&manifest).expect("runtime");
    let actor_message = envelope(&runtime, "client:bad", 1, packed_text("<actor-message-v1 \"hello\">"));
    let denied = propose_control_registry_command(&mut runtime, &actor_message).expect("deny actor message");
    assert_eq!(denied.decision, "deny");
    assert!(denied.log_entry.is_none());
    assert!(runtime.log_entries.is_empty());
    assert!(denied.registry_receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("non-control")));
    let transition = propose_control_registry_transition_core(&runtime, &actor_message).expect("pure deny");
    assert!(transition.state_after.is_none());

    let unknown = envelope(&runtime, "client:bad", 2, packed_text("<mystery-raft-payload-v1 \"malformed\">"));
    let denied = propose_control_registry_command(&mut runtime, &unknown).expect("deny unknown command");
    assert_eq!(denied.registry_receipt.diagnostics, vec!["unknown Raft command schema".to_owned()]);
    assert!(runtime.log_entries.is_empty());
}

#[test]
fn shell_wrappers_keep_the_invalid_harness_failure_and_message() {
    let error = parse_raft_group_manifest(&packed_text("<raft-group-manifest-v1>")).expect_err("short manifest");
    assert!(matches!(error, Failure::InvalidHarness(_)));
    assert_eq!(
        error.to_string(),
        "invalid harness artifact: expected <raft-group-manifest-v1 ...> with explicit profile"
    );
    let config = ClusterConsensusConfig {
        algorithm_profile: "raftt".to_owned(),
        ..ClusterConsensusConfig::default()
    };
    let error = validate_cluster_consensus_config(&config).expect_err("unknown profile");
    assert_eq!(error.to_string(), "invalid harness artifact: unsupported consensus algorithm profile raftt");
    let expected = molten_coordination_core::roster::ClusterConsensusConfig {
        algorithm_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        profile_version: Some(CONSENSUS_PROFILE_VERSION_RAFT.to_owned()),
        placement_ref: None,
        required_evidence_refs: Vec::new(),
    };
    assert_eq!(ClusterConsensusConfig::default().to_kernel(), expected);
}

#[test]
fn redb_store_persists_logs_snapshots_sessions_and_receipts() {
    let runtime = run_control_registry_fixture().expect("runtime");
    let snapshot = snapshot_control_registry(&RaftSnapshotInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        term: runtime.term,
        index: runtime.committed_index,
        state: runtime.state.value.clone(),
        log_refs: runtime.log_entries.iter().map(|entry| entry.entry_ref.clone()).collect(),
    })
    .expect("snapshot");
    let root = temp_dir("redb-store");
    let empty = control_registry_store_status(&root).expect("empty store status");
    assert_eq!(empty, ControlRegistryStoreStatus {
        log_count: 0,
        snapshot_count: 0,
        session_count: 0,
        receipt_count: 0,
    });
    persist_control_registry_runtime(&root, &runtime, &snapshot).expect("persist runtime");
    let status = control_registry_store_status(&root).expect("store status");
    let expected_log_count = u64::try_from(runtime.log_entries.len()).expect("log count");
    let expected_session_count = u64::try_from(runtime.state.client_sessions.len()).expect("session count");
    let expected_receipt_count =
        runtime.registry_receipts.len() + runtime.commit_receipts.len() + runtime.predicate_receipts.len();
    assert_eq!(status.log_count, expected_log_count);
    assert_eq!(status.snapshot_count, 1);
    assert_eq!(status.session_count, expected_session_count);
    assert_eq!(status.receipt_count, u64::try_from(expected_receipt_count).expect("receipt count"));
    std::fs::remove_dir_all(&root).expect("cleanup temp dir");
}
