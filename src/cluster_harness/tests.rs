use super::*;

fn test_ref(label: &str) -> String {
    crate::codec::content_ref_from_bytes(label.as_bytes())
}

fn parent_input() -> ParentInput {
    ParentInput {
        fixture_ref: test_ref("fixture"),
        command_plan_ref: test_ref("command-plan"),
        local_plan_ref: test_ref("local-plan"),
        local_run_ref: test_ref("local-run"),
        lifecycle_ref: test_ref("lifecycle"),
        drift_summary_ref: test_ref("drift"),
        cleanup_ref: test_ref("cleanup"),
        child_receipt_refs: vec![test_ref("child")],
        diagnostic_log_refs: vec![test_ref("log")],
        observed_artifact_kinds: REQUIRED_CLUSTER_RUN_ARTIFACT_KINDS.iter().map(|kind| (*kind).to_string()).collect(),
        required_artifact_kinds: REQUIRED_CLUSTER_RUN_ARTIFACT_KINDS.iter().map(|kind| (*kind).to_string()).collect(),
        unsupported_pass_claim: false,
        diagnostics: Vec::new(),
        caveats: vec!["test evidence is fixture-scoped".to_string()],
    }
}

#[test]
fn canonical_parent_binds_children_and_required_artifact_kinds() {
    // r[verify molten.testing.receipt_first_cluster_harness.cli_receipt_surface]
    // r[verify molten.testing.fixture_driven_cluster_execution.observation_gate]
    let receipt = build_parent(&parent_input()).expect("parent receipt");
    let rendered = crate::codec::to_text(&receipt.value).expect("parent text");

    assert_eq!(receipt.decision, RUN_DIRECTORY_PASS);
    assert!(receipt.diagnostics.is_empty());
    assert!(rendered.contains("cluster-harness-run-v1"));
    assert!(rendered.contains("child-receipts-bound"));
}

#[test]
fn canonical_parent_denies_missing_kind_and_unsupported_pass_claim() {
    // r[verify molten.testing.fixture_driven_cluster_execution.observation_gate]
    // r[verify molten.testing.receipt_first_cluster_harness.run_artifact_directory]
    let mut input = parent_input();
    input.observed_artifact_kinds.retain(|kind| kind != DRIFT_SUMMARY_KIND);
    input.unsupported_pass_claim = true;
    let receipt = build_parent(&input).expect("denied parent receipt");

    assert_eq!(receipt.decision, RUN_DIRECTORY_DENY);
    assert!(receipt.diagnostics.iter().any(|item| item == "cluster-run-unsupported-pass-claim"));
    assert!(
        receipt
            .diagnostics
            .iter()
            .any(|item| item == "cluster-run-missing-required-artifact-kind:cluster-harness-drift-summary")
    );
}

#[test]
fn child_timeout_or_orphan_and_stale_ticket_cleanup_are_denied() {
    // r[verify molten.testing.local_multiprocess_cluster_tier.cleanup_negatives]
    let child = child_process_value(&ChildProcessInput {
        node_id: "node:fixture-a".to_string(),
        phase: "start".to_string(),
        command_profile_ref: test_ref("command-profile"),
        diagnostic_log_ref: test_ref("diagnostic-log"),
        exit_code: None,
        timed_out: true,
        orphaned: true,
        succeeded: false,
    })
    .expect("denied child process receipt");
    let cleanup = cleanup_value(&CleanupInput {
        child_process_refs: vec![crate::codec::canonical_hash(&child).expect("child ref")],
        stopped_node_ids: Vec::new(),
        orphaned_processes: vec!["start:node:fixture-a".to_string()],
        removed_ticket_refs: Vec::new(),
        remaining_ticket_paths: vec!["fixture-a/stale-ticket.preserves".to_string()],
        cleanup_succeeded: false,
        caveats: vec!["negative fixture".to_string()],
    })
    .expect("denied cleanup receipt");

    assert_eq!(
        artifact_decision(&child, CHILD_PROCESS_KIND).expect("child decision"),
        Some(RUN_DIRECTORY_DENY.to_string())
    );
    assert_eq!(
        artifact_decision(&cleanup, CLEANUP_KIND).expect("cleanup decision"),
        Some(RUN_DIRECTORY_DENY.to_string())
    );
}

#[test]
fn failure_bundle_is_canonical_diagnostic_evidence_not_pass_evidence() {
    // r[verify molten.testing.cluster_failure_repro_bundles.bundle_schema]
    // r[verify molten.testing.cluster_failure_repro_bundles.privacy_and_nonpass]
    let parent = build_parent(&parent_input()).expect("parent receipt");
    let failure =
        crate::testbed::failure_value("execute", &crate::failures::Failure::invalid_harness("fixture failure"), vec![
            crate::codec::record("cluster-run-ref", vec![crate::codec::string(&parent.receipt_ref)]),
        ]);
    let bundle = crate::testbed::failure_repro_bundle_value_with_command(&failure, &[
        "molten".to_string(),
        "cluster".to_string(),
        "harness-verify".to_string(),
    ])
    .expect("failure repro bundle");
    let bundle_ref = crate::codec::canonical_hash(&bundle).expect("bundle ref");

    crate::codec::validate_content_ref(&bundle_ref).expect("valid bundle ref");
    assert!(crate::testbed::repro_bundle_report_value(&bundle).is_err());
}

#[test]
fn run_index_entry_count_is_bounded() {
    let index_with = |count: usize| {
        let mut index = format!("{}\n", super::runner::entry::RUN_INDEX_HEADER);
        for position in 0..count {
            index.push_str(&format!("artifact-{position}.preserves\tkind\t{}\tpreserves\n", test_ref("index")));
        }
        index
    };

    let at_limit = super::runner::observe::parse_run_index(&index_with(super::runner::entry::MAX_RUN_INDEX_ENTRIES))
        .expect("at-limit index");
    assert_eq!(at_limit.len(), super::runner::entry::MAX_RUN_INDEX_ENTRIES);
    let last_path = format!("artifact-{}.preserves", super::runner::entry::MAX_RUN_INDEX_ENTRIES - 1);
    assert_eq!(at_limit.last().map(|entry| entry.relative_path.as_str()), Some(last_path.as_str()));

    let past_limit =
        super::runner::observe::parse_run_index(&index_with(super::runner::entry::MAX_RUN_INDEX_ENTRIES + 1))
            .expect_err("one-past-limit index denied");
    let expected = format!(
        "cluster run index entry count {} exceeds maximum {}",
        super::runner::entry::MAX_RUN_INDEX_ENTRIES + 1,
        super::runner::entry::MAX_RUN_INDEX_ENTRIES
    );
    assert!(past_limit.to_string().contains(&expected));
}

#[test]
fn run_index_byte_size_is_bounded() {
    let header = format!("{}\n", super::runner::entry::RUN_INDEX_HEADER);
    let suffix = "\tkind\tref\tpreserves\n";
    let payload = "y".repeat(super::runner::entry::MAX_RUN_INDEX_BYTES - header.len() - 1 - suffix.len());
    let mut index = format!("{header}x{payload}{suffix}");
    assert_eq!(index.len(), super::runner::entry::MAX_RUN_INDEX_BYTES);
    assert_eq!(
        super::runner::observe::parse_run_index(&index).expect("maximum-byte index").len(),
        1,
        "maximum-size index keeps its single admitted entry"
    );
    index.push('x');
    let error = super::runner::observe::parse_run_index(&index).expect_err("oversized index denied");
    assert!(error.to_string().contains("cluster run index exceeds 4194304 bytes"));
}

#[test]
fn child_timeout_ceiling_admits_signed_startup_and_still_bounds_a_child() {
    // r[verify molten.testing.receipt_first_cluster_harness.fixture_executable_runner]
    let mut input = ExecutionInput {
        fixture_path: std::path::PathBuf::from("missing-fixture.cluster"),
        state_root: std::path::PathBuf::from("missing-state"),
        output_directory: std::path::PathBuf::from("missing-run"),
        node_binary: std::path::PathBuf::from("missing-node"),
        source_trust: None,
        child_timeout_ms: MAX_CLUSTER_CHILD_TIMEOUT_MS,
        force: false,
    };
    let admitted = execute(&input).expect_err("a missing fixture still fails planning");
    assert!(
        !admitted.to_string().contains("child timeout must be between"),
        "the admitted ceiling must pass timeout validation: {admitted}"
    );
    input.child_timeout_ms = MAX_CLUSTER_CHILD_TIMEOUT_MS + 1;
    let denied = execute(&input).expect_err("one millisecond past the ceiling is denied");
    assert!(
        denied.to_string().contains(&format!(
            "cluster child timeout must be between 1 and {MAX_CLUSTER_CHILD_TIMEOUT_MS} milliseconds"
        )),
        "{denied}"
    );
    assert_eq!(MAX_CLUSTER_CHILD_TIMEOUT_MS, 1_800_000, "signed startup needs minutes, not seconds");
}
