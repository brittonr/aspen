use super::*;

pub const DEFAULT_CLUSTER_CHILD_TIMEOUT_MS: u64 = 30_000;
/// A signed child start authenticates the whole producer output and re-measures its retained build
/// closure before admission, which takes minutes on a loaded host; the ceiling admits that cost
/// while still bounding a runaway child. Unsigned children follow the same policy.
pub const MAX_CLUSTER_CHILD_TIMEOUT_MS: u64 = 1_800_000;
pub(super) const CHILD_POLL_INTERVAL_MS: u64 = 10;
pub(super) const MAX_TICKET_FILES: usize = 1_024;
pub(in crate::cluster_harness) const RUN_INDEX_HEADER: &str = "molten.cluster-run-index.v1";
pub(super) const RUN_INDEX_FIELD_COUNT: usize = 4;
pub(super) const RUN_INDEX_REF_FIELD: usize = 2;
pub(super) const RUN_INDEX_FORMAT_FIELD: usize = 3;
pub(super) const RUN_INDEX_ENTRY_LINE_OFFSET: usize = 2;
// One past molten-core's run-artifact cap, so an oversized index still reaches the core
// too-many-artifacts diagnostic.
pub(in crate::cluster_harness) const MAX_RUN_INDEX_ENTRIES: usize = molten_core::cluster_harness::MAX_RUN_ARTIFACTS + 1;
pub(in crate::cluster_harness) const MAX_RUN_INDEX_BYTES: usize = 4 * 1_024 * 1_024;
pub(super) const RUN_INDEX_FILE: &str = "artifact-index.tsv";
pub(super) const VERIFICATION_FILE: &str = "verification.preserves";
pub(super) const FAILURE_BUNDLE_FILE: &str = "failure-repro-bundle.preserves";
pub(super) const FAILURE_BUNDLE_VERIFICATION_FILE: &str = "failure-repro-verification.preserves";
pub(super) const FIXTURE_METADATA_FILE: &str = "fixture-metadata.preserves";
pub(super) const COMMAND_PLAN_FILE: &str = "command-plan.preserves";
pub(super) const LOCAL_PLAN_FILE: &str = "derived-plan.preserves";
pub(super) const LOCAL_EXECUTABLE_RUN_FILE: &str = "local-executable-run.preserves";
pub(super) const LIFECYCLE_FILE: &str = "cluster-lifecycle-receipt.preserves";
pub(super) const DRIFT_SUMMARY_FILE: &str = "drift-summary.preserves";
pub(super) const CLEANUP_FILE: &str = "cleanup-receipt.preserves";
pub(super) const PARENT_RUN_FILE: &str = "cluster-run-receipt.preserves";
pub(super) const TEXT_ARTIFACT_DOMAIN: &str = "molten.testing.cluster-harness-text-artifact.v1";
pub(super) const FIXTURE_DOMAIN: &str = "molten.testing.cluster-harness-fixture.v1";
pub(super) const COMMAND_PROFILE_DOMAIN: &str = "molten.testing.cluster-harness-command-profile.v1";
pub(super) const EXPECTED_ARTIFACT_DOMAIN: &str = "molten.testing.cluster-harness-expected-artifact.v1";
pub(super) const CLEANUP_POLICY: &str = "cleanup-required";
pub(super) const TICKET_STATUS_CURRENT: &str = "current";
pub(super) const WORKFLOW_ID: &str = "receipt-first-cluster-harness";
pub(super) const WORKFLOW_MAX_REQUESTS: &str = "1";

#[derive(Debug, Clone)]
pub struct ExecutionInput {
    pub fixture_path: std::path::PathBuf,
    pub state_root: std::path::PathBuf,
    pub output_directory: std::path::PathBuf,
    pub node_binary: std::path::PathBuf,
    /// Operator-selected startup source trust installed in every initialized node root.
    pub source_trust: Option<std::path::PathBuf>,
    pub child_timeout_ms: u64,
    pub force: bool,
}

#[derive(Debug, Clone)]
pub struct Execution {
    pub decision: String,
    pub parent_ref: String,
    pub verification_ref: String,
    pub failure_bundle_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub output_directory: std::path::PathBuf,
}

#[derive(Debug, Clone)]
pub struct RunDirectoryVerification {
    pub decision: String,
    pub index_ref: String,
    pub receipt: RunVerificationReceipt,
}

#[derive(Debug)]
pub(super) struct ChildExecution {
    pub(super) node_id: String,
    pub(super) phase: String,
    pub(super) process_ref: String,
    pub(super) value: IoValue,
    pub(super) succeeded: bool,
    pub(super) timed_out: bool,
    pub(super) orphaned: bool,
    pub(super) diagnostic: Option<String>,
}

#[derive(Debug, Default)]
pub(super) struct NodeArtifacts {
    pub(super) config_ref: Option<String>,
    pub(super) identity_ref: Option<String>,
    pub(super) startup_ref: Option<String>,
    pub(super) workflow_ref: Option<String>,
    pub(super) heartbeat_ref: Option<String>,
    pub(super) health_ref: Option<String>,
    pub(super) control_ref: Option<String>,
    pub(super) shutdown_ref: Option<String>,
    pub(super) stop_control_ref: Option<String>,
}

#[derive(Debug)]
pub(super) struct PreparedArtifact {
    pub(super) entry: molten_core::cluster_harness::RunArtifactIndexEntry,
    pub(super) value: IoValue,
}

// r[impl molten.testing.receipt_first_cluster_harness.cli_receipt_surface]
// r[impl molten.testing.receipt_first_cluster_harness.fixture_executable_runner]
// r[impl molten.testing.fixture_driven_cluster_execution.fixture_source_of_truth]
// r[impl molten.testing.local_multiprocess_cluster_tier.middle_tier]
pub fn execute(input: &ExecutionInput) -> crate::failures::Result<Execution> {
    validate_execution_input(input)?;
    let planned = plan_run(input)?;
    prepare_output_roots(input)?;
    let evidence = record_run_evidence(input, planned)?;
    finish_run(input, evidence)
}

/// The cluster plan, fixture identity, and plan artifacts one harness run executes against.
pub(super) struct PlannedRun {
    pub(super) plan: crate::cluster::Plan,
    pub(super) node_ids: Vec<String>,
    pub(super) fixture_ref: String,
    pub(super) caveats: Vec<String>,
    pub(super) expected_kinds: Vec<String>,
    pub(super) command_plan_ref: String,
    pub(super) local_plan_input: crate::multinode_core::LocalMultiprocessPlanInput,
    pub(super) artifacts: Vec<PreparedArtifact>,
}

/// Reads and plans the fixture, and prepares the fixture metadata, command plan, and local plan
/// artifacts.
pub(super) fn plan_run(input: &ExecutionInput) -> crate::failures::Result<PlannedRun> {
    use std::io::Read as _;

    let mut fixture_source = String::new();
    std::fs::File::open(&input.fixture_path)
        .map_err(crate::failures::Failure::from)?
        .take(crate::cluster::MAX_CLUSTER_MANIFEST_BYTES as u64 + 1)
        .read_to_string(&mut fixture_source)
        .map_err(crate::failures::Failure::from)?;
    let node_names = crate::cluster::parse_manifest(&fixture_source)?;
    let plan = crate::cluster::plan(&input.state_root, &node_names)?;
    let node_ids = plan.nodes.iter().map(|node| node.node_id.clone()).collect::<Vec<_>>();
    let fixture_ref = content_ref_for_text(FIXTURE_DOMAIN, &fixture_source);
    let caveats = caveats();
    let expected_kinds = expected_artifact_kinds();
    let fixture_value = fixture_metadata_value(&fixture_ref, &node_ids, &caveats)?;
    let command_plan = command_plan_value(&fixture_ref, &node_ids, input.child_timeout_ms, &expected_kinds)?;
    let command_plan_ref = crate::codec::canonical_hash(&command_plan)?;
    let local_plan_input = local_plan_input(&plan, &fixture_ref, &command_plan_ref, &expected_kinds, &caveats);
    let local_plan = crate::multinode_core::build_local_multiprocess_plan(&local_plan_input)?;

    let mut artifacts = Vec::new();
    push_artifact(&mut artifacts, FIXTURE_METADATA_FILE, FIXTURE_METADATA_KIND, fixture_value)?;
    push_artifact(&mut artifacts, COMMAND_PLAN_FILE, COMMAND_PLAN_KIND, command_plan)?;
    push_artifact(&mut artifacts, LOCAL_PLAN_FILE, LOCAL_PLAN_KIND, local_plan.value.clone())?;
    Ok(PlannedRun {
        plan,
        node_ids,
        fixture_ref,
        caveats,
        expected_kinds,
        command_plan_ref,
        local_plan_input,
        artifacts,
    })
}

/// The child executions, skip diagnostics, and per-phase outcomes of the node lifecycle phases.
pub(super) struct LifecyclePhases {
    pub(super) child_executions: Vec<ChildExecution>,
    pub(super) diagnostics: Vec<String>,
    pub(super) is_init_passed: bool,
    pub(super) is_start_passed: bool,
    pub(super) is_workflow_passed: bool,
    pub(super) is_status_passed: bool,
    pub(super) is_stop_passed: bool,
}

impl LifecyclePhases {
    pub(super) const fn all_passed(&self) -> bool {
        self.is_init_passed
            && self.is_start_passed
            && self.is_workflow_passed
            && self.is_status_passed
            && self.is_stop_passed
    }
}

/// Runs init, start, workflow, and status on every node in order, each only after the previous
/// phase passed, then stops the started nodes in reverse order.
pub(super) fn run_lifecycle_phases(
    input: &ExecutionInput,
    plan: &crate::cluster::Plan,
    artifacts: &mut impl crate::bounded::VecSink<PreparedArtifact>,
) -> crate::failures::Result<LifecyclePhases> {
    let step = |phase| PhaseStep { input, plan, phase };
    let mut child_executions = Vec::new();
    let mut diagnostics = Vec::new();
    let is_init_passed = execute_phase_for_nodes(step("init"), &mut child_executions, artifacts, init_node_args)?;
    if is_init_passed {
        provision_source_trust(input, plan)?;
    }
    let is_start_passed = if is_init_passed {
        execute_phase_for_nodes(step("start"), &mut child_executions, artifacts, start_node_args)?
    } else {
        diagnostics.push("cluster-harness-start-skipped-after-init-failure".to_string());
        false
    };
    let is_workflow_passed = if is_start_passed {
        execute_phase_for_nodes(step("workflow"), &mut child_executions, artifacts, workflow_node_args)?
    } else {
        diagnostics.push("cluster-harness-workflow-skipped-after-start-failure".to_string());
        false
    };
    let is_status_passed = if is_workflow_passed {
        execute_phase_for_nodes(step("status"), &mut child_executions, artifacts, status_node_args)?
    } else {
        diagnostics.push("cluster-harness-status-skipped-after-workflow-failure".to_string());
        false
    };
    let is_stop_passed = if is_start_passed {
        execute_phase_for_nodes_reverse(step("stop"), &mut child_executions, artifacts, stop_node_args)?
    } else {
        true
    };
    Ok(LifecyclePhases {
        child_executions,
        diagnostics,
        is_init_passed,
        is_start_passed,
        is_workflow_passed,
        is_status_passed,
        is_stop_passed,
    })
}

pub(super) fn init_node_args(node: &crate::cluster::NodePlan) -> Vec<std::ffi::OsString> {
    vec![
        std::ffi::OsString::from("node"),
        std::ffi::OsString::from("init"),
        std::ffi::OsString::from("--state-root"),
        node.state_root.as_os_str().to_os_string(),
        std::ffi::OsString::from("--node-id"),
        std::ffi::OsString::from(&node.node_id),
    ]
}

pub(super) fn start_node_args(node: &crate::cluster::NodePlan) -> Vec<std::ffi::OsString> {
    vec![
        std::ffi::OsString::from("node"),
        std::ffi::OsString::from("run"),
        std::ffi::OsString::from("--state-root"),
        node.state_root.as_os_str().to_os_string(),
    ]
}

pub(super) fn workflow_node_args(node: &crate::cluster::NodePlan) -> Vec<std::ffi::OsString> {
    vec![
        std::ffi::OsString::from("node"),
        std::ffi::OsString::from("run-loop"),
        std::ffi::OsString::from("--state-root"),
        node.state_root.as_os_str().to_os_string(),
        std::ffi::OsString::from("--max-requests"),
        std::ffi::OsString::from(WORKFLOW_MAX_REQUESTS),
        std::ffi::OsString::from("--receipt-out"),
        node.state_root.join("cluster-harness-workflow.preserves").into_os_string(),
        std::ffi::OsString::from("--heartbeat-out"),
        node.state_root.join("cluster-harness-heartbeat.preserves").into_os_string(),
    ]
}

pub(super) fn status_node_args(node: &crate::cluster::NodePlan) -> Vec<std::ffi::OsString> {
    vec![
        std::ffi::OsString::from("node"),
        std::ffi::OsString::from("status"),
        std::ffi::OsString::from("--state-root"),
        node.state_root.as_os_str().to_os_string(),
    ]
}

pub(super) fn stop_node_args(node: &crate::cluster::NodePlan) -> Vec<std::ffi::OsString> {
    vec![
        std::ffi::OsString::from("node"),
        std::ffi::OsString::from("stop"),
        std::ffi::OsString::from("--state-root"),
        node.state_root.as_os_str().to_os_string(),
    ]
}

/// Everything the parent receipt, run index, and failure bundle are built from once the nodes have
/// run.
pub(super) struct RunEvidence {
    pub(super) plan: PlannedRun,
    pub(super) child_executions: Vec<ChildExecution>,
    pub(super) diagnostics: Vec<String>,
    pub(super) child_process_refs: Vec<String>,
    pub(super) child_receipt_refs: Vec<String>,
    pub(super) cleanup_ref: String,
    pub(super) lifecycle_ref: String,
    pub(super) drift_ref: String,
    pub(super) local_plan_ref: String,
    pub(super) local_run_ref: String,
}
