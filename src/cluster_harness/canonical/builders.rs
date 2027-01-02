use super::*;
pub type IoValue = preserves::IOValue;

mod kinds {
    pub const FIXTURE_METADATA_KIND: &str = "cluster-harness-fixture-metadata";
    pub const COMMAND_PLAN_KIND: &str = "cluster-harness-command-plan";
    pub const LOCAL_PLAN_KIND: &str = "local-multiprocess-plan";
    pub const LOCAL_EXECUTABLE_RUN_KIND: &str = "local-multiprocess-executable-run";
    pub const CLUSTER_LIFECYCLE_KIND: &str = "cluster-lifecycle-run";
    pub const DRIFT_SUMMARY_KIND: &str = "cluster-harness-drift-summary";
    pub const CHILD_PROCESS_KIND: &str = "cluster-harness-child-process";
    pub const CLEANUP_KIND: &str = "cluster-harness-cleanup";
    pub const CLUSTER_RUN_KIND: &str = "cluster-harness-run";
    pub const VERIFICATION_KIND: &str = "cluster-run-verification";
    pub const DIAGNOSTIC_LOG_KIND: &str = "cluster-harness-diagnostic-log";
}
pub use self::kinds::*;

pub(super) const FIXTURE_METADATA_SCHEMA: &str = "molten.testing.cluster-harness-fixture-metadata.v1";
pub(super) const COMMAND_PLAN_SCHEMA: &str = "molten.testing.cluster-harness-command-plan.v1";
pub(super) const DRIFT_SUMMARY_SCHEMA: &str = "molten.testing.cluster-harness-drift-summary.v1";
pub(super) const CHILD_PROCESS_SCHEMA: &str = "molten.testing.cluster-harness-child-process.v1";
pub(super) const CLEANUP_SCHEMA: &str = "molten.testing.cluster-harness-cleanup.v1";
pub(super) const CLUSTER_RUN_SCHEMA: &str = "molten.testing.cluster-harness-run.v1";
pub(super) const VERIFICATION_SCHEMA: &str = "molten.testing.cluster-run-verification.v1";
pub(super) const PASS_DECISION: &str = "pass";
pub(super) const DENY_DECISION: &str = "deny";
pub(super) const NONE_VALUE: &str = "none";
pub(super) const DIAGNOSTIC_ONLY: &str = "diagnostic-only";
pub(super) const CLUSTER_RUN_RECORD_ARITY: u64 = 16;
pub(super) const LOCAL_PLAN_RECORD_ARITY: u64 = 10;
pub(super) const LOCAL_EXECUTABLE_RUN_RECORD_ARITY: u64 = 15;
pub(super) const CLUSTER_LIFECYCLE_RECORD_ARITY: u64 = 12;
pub(super) const CHILD_PROCESS_RECORD_ARITY: u64 = 10;
pub(super) const CLEANUP_RECORD_ARITY: u64 = 9;

mod records {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ChildProcessInput {
        pub node_id: String,
        pub phase: String,
        pub command_profile_ref: String,
        pub diagnostic_log_ref: String,
        pub exit_code: Option<i32>,
        pub timed_out: bool,
        pub orphaned: bool,
        pub succeeded: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CleanupInput {
        pub child_process_refs: Vec<String>,
        pub stopped_node_ids: Vec<String>,
        pub orphaned_processes: Vec<String>,
        pub removed_ticket_refs: Vec<String>,
        pub remaining_ticket_paths: Vec<String>,
        pub cleanup_succeeded: bool,
        pub caveats: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ParentInput {
        pub fixture_ref: String,
        pub command_plan_ref: String,
        pub local_plan_ref: String,
        pub local_run_ref: String,
        pub lifecycle_ref: String,
        pub drift_summary_ref: String,
        pub cleanup_ref: String,
        pub child_receipt_refs: Vec<String>,
        pub diagnostic_log_refs: Vec<String>,
        pub observed_artifact_kinds: Vec<String>,
        pub required_artifact_kinds: Vec<String>,
        pub unsupported_pass_claim: bool,
        pub diagnostics: Vec<String>,
        pub caveats: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ParentReceipt {
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub receipt_ref: String,
        pub value: IoValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RunVerificationReceipt {
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub verification_ref: String,
        pub value: IoValue,
    }
}
pub use self::records::*;

// r[impl molten.testing.fixture_driven_cluster_execution.fixture_source_of_truth]
pub fn fixture_metadata_value(
    fixture_ref: &str,
    node_ids: &[String],
    caveats: &[String],
) -> crate::failures::Result<IoValue> {
    crate::codec::validate_content_ref(fixture_ref)?;
    validate_non_empty_strings("fixture node", node_ids)?;
    validate_non_empty_strings("fixture caveat", caveats)?;
    Ok(crate::codec::record("cluster-harness-fixture-metadata-v1", vec![
        crate::codec::string(FIXTURE_METADATA_SCHEMA),
        crate::codec::record("fixture", vec![crate::codec::string(fixture_ref)]),
        crate::codec::record("source-kind", vec![crate::codec::string("cluster-manifest-fixture")]),
        crate::codec::record("nodes", vec![strings_sequence(node_ids)]),
        crate::codec::record("caveats", vec![strings_sequence(caveats)]),
        crate::codec::checks_value(&[
            ("fixture-content-addressed", PASS_DECISION),
            ("fixture-is-source-of-truth", PASS_DECISION),
        ]),
    ]))
}

// r[impl molten.testing.fixture_driven_cluster_execution.fixture_source_of_truth]
pub fn command_plan_value(
    fixture_ref: &str,
    node_ids: &[String],
    child_timeout_ms: u64,
    expected_artifact_kinds: &[String],
) -> crate::failures::Result<IoValue> {
    crate::codec::validate_content_ref(fixture_ref)?;
    if child_timeout_ms == 0 {
        return Err(crate::failures::Failure::invalid_harness("cluster harness child timeout must be positive"));
    }
    validate_non_empty_strings("command plan node", node_ids)?;
    validate_non_empty_strings("expected artifact kind", expected_artifact_kinds)?;
    debug_assert!(child_timeout_ms > 0);
    debug_assert!(!node_ids.is_empty());
    let phases = ["init", "start", "workflow", "status", "stop"].into_iter().map(crate::codec::string).collect();
    Ok(crate::codec::record("cluster-harness-command-plan-v1", vec![
        crate::codec::string(COMMAND_PLAN_SCHEMA),
        crate::codec::record("fixture", vec![crate::codec::string(fixture_ref)]),
        crate::codec::record("nodes", vec![strings_sequence(node_ids)]),
        crate::codec::record("phases", vec![crate::codec::sequence(phases)]),
        crate::codec::record("child-timeout-ms", vec![crate::codec::u64_value(child_timeout_ms)]),
        crate::codec::record("expected-artifact-kinds", vec![strings_sequence(expected_artifact_kinds)]),
        crate::codec::checks_value(&[
            ("timeout-explicit", PASS_DECISION),
            ("init-start-status-stop-explicit", PASS_DECISION),
        ]),
    ]))
}

pub fn unavailable_lifecycle_value(
    fixture_ref: &str,
    node_ids: &[String],
    diagnostics: &[String],
    caveats: &[String],
) -> crate::failures::Result<IoValue> {
    crate::codec::validate_content_ref(fixture_ref)?;
    validate_non_empty_strings("unavailable lifecycle node", node_ids)?;
    validate_non_empty_strings("unavailable lifecycle diagnostic", diagnostics)?;
    validate_non_empty_strings("unavailable lifecycle caveat", caveats)?;
    debug_assert!(!node_ids.is_empty());
    debug_assert!(!diagnostics.is_empty());
    Ok(crate::codec::record("cluster-lifecycle-run-v1", vec![
        crate::codec::string("molten.testing.cluster-lifecycle-run.v1"),
        crate::codec::record("decision", vec![crate::codec::string(DENY_DECISION)]),
        crate::codec::record("workflow", vec![crate::codec::string("receipt-first-cluster-harness")]),
        crate::codec::record("manifest", vec![crate::codec::string(fixture_ref)]),
        crate::codec::record("nodes", vec![strings_sequence(node_ids)]),
        crate::codec::record("phases", vec![crate::codec::sequence(Vec::new())]),
        crate::codec::record("node-summaries", vec![crate::codec::sequence(Vec::new())]),
        crate::codec::record("already-running", vec![crate::codec::sequence(Vec::new())]),
        crate::codec::record("stop-order", vec![crate::codec::sequence(Vec::new())]),
        crate::codec::record("diagnostics", vec![strings_sequence(diagnostics)]),
        crate::codec::record("caveats", vec![strings_sequence(caveats)]),
        crate::codec::checks_value(&[
            ("lifecycle-unavailable-is-not-pass", DENY_DECISION),
            ("stdout-not-evidence", PASS_DECISION),
        ]),
    ]))
}

// r[impl molten.testing.receipt_first_cluster_harness.run_artifact_directory]
pub fn drift_summary_value(summary: &crate::drift_core::ReceiptSummary) -> crate::failures::Result<IoValue> {
    if summary.workflow.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness("cluster drift summary workflow must be non-empty"));
    }
    debug_assert!(!summary.workflow.trim().is_empty());
    let fields = summary
        .fields
        .iter()
        .map(|field| {
            crate::codec::record("field", vec![
                crate::codec::record("path", vec![crate::codec::string(&field.path)]),
                crate::codec::record("value", vec![crate::codec::string(&field.value)]),
                crate::codec::record("is-ref", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(
                    field.is_ref,
                ))]),
            ])
        })
        .collect::<Vec<_>>();
    debug_assert_eq!(fields.len(), summary.fields.len());
    let expected_equalities = vec![
        crate::codec::string("fixture-manifest-ref"),
        crate::codec::string("phase-decisions"),
        crate::codec::string("ordered-membership"),
        crate::codec::string("reverse-stop-order"),
    ];
    let allowed_variances = vec![
        crate::codec::string("node-config-and-identity-refs"),
        crate::codec::string("node-lifecycle-receipt-refs"),
        crate::codec::string("temporary-state-roots"),
        crate::codec::string("diagnostic-logs"),
    ];
    Ok(crate::codec::record("cluster-harness-drift-summary-v1", vec![
        crate::codec::string(DRIFT_SUMMARY_SCHEMA),
        crate::codec::record("workflow", vec![crate::codec::string(&summary.workflow)]),
        crate::codec::record("fields", vec![crate::codec::sequence(fields)]),
        crate::codec::record("expected-equalities", vec![crate::codec::sequence(expected_equalities)]),
        crate::codec::record("allowed-variances", vec![crate::codec::sequence(allowed_variances)]),
        crate::codec::record("evidence-scope", vec![crate::codec::string(DIAGNOSTIC_ONLY)]),
        crate::codec::checks_value(&[
            ("canonical-receipt-summary", PASS_DECISION),
            ("logs-not-equality-evidence", PASS_DECISION),
        ]),
    ]))
}

// r[impl molten.testing.local_multiprocess_cluster_tier.middle_tier]
// r[impl molten.testing.local_multiprocess_cluster_tier.cleanup_negatives]
pub fn child_process_value(input: &ChildProcessInput) -> crate::failures::Result<IoValue> {
    if input.node_id.trim().is_empty() || input.phase.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness("cluster child process requires node and phase"));
    }
    crate::codec::validate_content_ref(&input.command_profile_ref)?;
    crate::codec::validate_content_ref(&input.diagnostic_log_ref)?;
    debug_assert!(!input.node_id.trim().is_empty());
    debug_assert!(!input.phase.trim().is_empty());
    let decision = if input.succeeded && !input.timed_out && !input.orphaned {
        PASS_DECISION
    } else {
        DENY_DECISION
    };
    let exit_code = input.exit_code.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |code| crate::codec::record("some", vec![crate::codec::string(code.to_string())]),
    );
    Ok(crate::codec::record("cluster-harness-child-process-v1", vec![
        crate::codec::string(CHILD_PROCESS_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(decision)]),
        crate::codec::record("node", vec![crate::codec::string(&input.node_id)]),
        crate::codec::record("phase", vec![crate::codec::string(&input.phase)]),
        crate::codec::record("command-profile", vec![crate::codec::string(&input.command_profile_ref)]),
        crate::codec::record("diagnostic-log", vec![crate::codec::string(&input.diagnostic_log_ref)]),
        crate::codec::record("exit-code", vec![exit_code]),
        crate::codec::record("timed-out", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(
            input.timed_out,
        ))]),
        crate::codec::record("orphaned", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(
            input.orphaned,
        ))]),
        crate::codec::checks_value(&[
            ("child-exited-successfully", status(input.succeeded)),
            ("child-within-timeout", status(!input.timed_out)),
            ("child-reaped", status(!input.orphaned)),
            ("logs-diagnostic-only", PASS_DECISION),
        ]),
    ]))
}

// r[impl molten.testing.local_multiprocess_cluster_tier.cleanup_negatives]
pub fn cleanup_value(input: &CleanupInput) -> crate::failures::Result<IoValue> {
    validate_refs("cleanup child process", &input.child_process_refs)?;
    validate_refs("cleanup removed ticket", &input.removed_ticket_refs)?;
    validate_non_empty_strings("cleanup caveat", &input.caveats)?;
    let decision =
        if input.cleanup_succeeded && input.orphaned_processes.is_empty() && input.remaining_ticket_paths.is_empty() {
            PASS_DECISION
        } else {
            DENY_DECISION
        };
    debug_assert!(!input.caveats.is_empty());
    debug_assert!(matches!(decision, PASS_DECISION | DENY_DECISION));
    Ok(crate::codec::record("cluster-harness-cleanup-v1", vec![
        crate::codec::string(CLEANUP_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(decision)]),
        crate::codec::record("child-processes", vec![refs_sequence(&input.child_process_refs)]),
        crate::codec::record("stopped-nodes", vec![strings_sequence(&input.stopped_node_ids)]),
        crate::codec::record("orphaned-processes", vec![strings_sequence(&input.orphaned_processes)]),
        crate::codec::record("removed-tickets", vec![refs_sequence(&input.removed_ticket_refs)]),
        crate::codec::record("remaining-ticket-paths", vec![strings_sequence(&input.remaining_ticket_paths)]),
        crate::codec::record("caveats", vec![strings_sequence(&input.caveats)]),
        crate::codec::checks_value(&[
            ("no-orphaned-processes", status(input.orphaned_processes.is_empty())),
            ("no-stale-ticket-files", status(input.remaining_ticket_paths.is_empty())),
            ("cleanup-completed", status(input.cleanup_succeeded)),
        ]),
    ]))
}
