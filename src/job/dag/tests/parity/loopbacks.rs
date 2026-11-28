//! The copy case's sync (denied without provenance, installing, then already present), admission
//! and execution loopbacks, and the worker fixture's delivery, schedule receipt and replays.
//!
//! Admission binds the clean Octet gate fixture, whose config and profile hashes, and the
//! source-gate validation that checks them, cover the bytes of the root `Cargo.toml` and
//! `dylint.toml`. Every row downstream of an admission therefore pins the workspace those bytes
//! came from: the gated groups pin `tests/fixtures/job-dag-parity/`, the base commit's
//! (`6c0716b44`) two files, so later manifest edits (a new workspace member, a dependency bump)
//! cannot move them.

use super::*;

pub(super) const COPY_ROWS: &[&str] = &[
    "loopback.copy.job_ref",
    "loopback.copy.artifact_ref",
    "loopback.copy.sync.",
    "loopback.copy.execution.run.",
];
pub(super) const COPY_GATED_ROWS: &[&str] = &["loopback.copy.admission.", "loopback.copy.execution.pass"];
pub(super) const WORKER_ROWS: &[&str] = &["loopback.worker.job_ref", "loopback.worker.sync_ref"];
pub(super) const WORKER_GATED_ROWS: &[&str] = &[
    "loopback.worker.admission_ref",
    "loopback.worker.execution_request_ref",
    "loopback.worker.delivery.",
    "loopback.worker.result.",
    "loopback.worker.receipt_ref",
    "loopback.worker.schedule.",
    "loopback.worker.replay",
];

/// The base commit's root `Cargo.toml` and `dylint.toml`.
const BASE_WORKSPACE: crate::quality::manifest_override::RootFiles = crate::quality::manifest_override::RootFiles {
    cargo: include_str!("../../../../../tests/fixtures/job-dag-parity/Cargo.toml.base"),
    dylint: include_str!("../../../../../tests/fixtures/job-dag-parity/dylint.toml.base"),
};

/// The base workspace with a `dylint.toml` no checkout holds.
const MOVED_WORKSPACE: crate::quality::manifest_override::RootFiles = crate::quality::manifest_override::RootFiles {
    dylint: "# moved\n",
    ..BASE_WORKSPACE
};

/// Pins the base workspace for this thread's Octet gate fixture and validation.
fn pin_base_manifest() -> crate::quality::manifest_override::PinGuard {
    crate::quality::manifest_override::pin(BASE_WORKSPACE)
}

/// The clean gate fixture built under `built`, validated for job admission under `validated`.
fn gate_decision(
    built: crate::quality::manifest_override::RootFiles,
    validated: crate::quality::manifest_override::RootFiles,
) -> String {
    let gate = {
        let _built = crate::quality::manifest_override::pin(built);
        crate::octet_gate::synthetic_clean_octet_gate_receipt_for_tests().expect("pinned gate fixture")
    };
    let _validated = crate::quality::manifest_override::pin(validated);
    let input = crate::octet_gate::OctetSourceGateValidationInput {
        consumer: "job-remote-admission".to_string(),
        subject_ref: test_ref("pinned-gate-job"),
        receipt_value: Some(gate),
        source_scope: Vec::new(),
    };
    crate::octet_gate::validate_octet_source_gate(&input).expect("pinned gate validation").decision
}

#[test]
fn pinned_manifest_binds_gate_fixture_and_validation() {
    assert_eq!(gate_decision(BASE_WORKSPACE, BASE_WORKSPACE), "pass");
    assert_eq!(gate_decision(MOVED_WORKSPACE, MOVED_WORKSPACE), "pass");
    assert_eq!(gate_decision(BASE_WORKSPACE, MOVED_WORKSPACE), "deny");
}

#[test]
fn dropped_pin_restores_live_workspace() {
    let live = crate::octet_gate::synthetic_clean_octet_gate_receipt_for_tests().expect("live gate fixture");
    let moved = {
        let _moved = crate::quality::manifest_override::pin(MOVED_WORKSPACE);
        crate::octet_gate::synthetic_clean_octet_gate_receipt_for_tests().expect("moved gate fixture")
    };
    let restored = crate::octet_gate::synthetic_clean_octet_gate_receipt_for_tests().expect("restored gate fixture");
    assert_ne!(moved, live);
    assert_eq!(restored, live);
}

fn sync(case: &CopyCase, provenance_values: &[IoValue]) -> JobSyncLoopback {
    sync_loopback(SyncLoopbackInput {
        source_registry: &case.source,
        target_registry: &case.target,
        request_value: &case.request,
        provenance_values,
        build_verification_values: &[],
    })
    .expect("parity sync loopback")
}

/// The capture's sync sequence on the copy case: denied without provenance, installing with the
/// reviewed provenance of every artifact, then already present. Returns the installing receipt's
/// ref with the rows.
fn sync_rows(case: &CopyCase) -> (String, [(String, String); 4]) {
    let denied = sync(case, &[]);
    let provenance = reviewed_provenance_values(&[
        case.base.artifact_ref.clone(),
        case.source_stage.artifact_ref.clone(),
        case.stage.artifact_ref.clone(),
        case.installed_job.artifact_ref.clone(),
    ]);
    let synced = sync(case, &provenance);
    let second = sync(case, &provenance);
    let rows = [
        row("loopback.copy.sync.plan_ref", denied.plan.plan_ref),
        row(&format!("loopback.copy.sync.no_provenance.{}", denied.decision), denied.receipt_ref),
        row(&format!("loopback.copy.sync.install.{}", synced.decision), synced.receipt_ref),
        row(&format!("loopback.copy.sync.noop.{}", second.decision), second.receipt_ref),
    ];
    (hashed(&synced.receipt_value), rows)
}

/// The copy case after its sync sequence, admission and execution loopbacks.
struct CopyRun {
    case: CopyCase,
    sync_rows: [(String, String); 4],
    flow: CopyFlow,
    execution: JobExecutionLoopback,
}

fn copy_run() -> CopyRun {
    let case = copy_case();
    let (sync_ref, sync_rows) = sync_rows(&case);
    let flow = passing_flow(&case, sync_ref);
    let (_, execution) = passing_execution(&case, &flow);
    CopyRun {
        case,
        sync_rows,
        flow,
        execution,
    }
}

#[test]
fn copy_sync_and_run_rows_match_base_capture() {
    let CopyRun {
        case,
        sync_rows,
        execution,
        ..
    } = copy_run();
    let output_refs = &execution.run.as_ref().expect("execution run").output_refs;
    let rows = [
        row("loopback.copy.job_ref", case.installed_job.job_ref.as_str()),
        row("loopback.copy.artifact_ref", case.installed_job.artifact_ref.as_str()),
        row("loopback.copy.execution.run.output_refs", listing(output_refs)),
    ];
    pin_group(COPY_ROWS, sync_rows.into_iter().chain(rows));
}

#[test]
fn copy_admission_and_execution_match_base_capture_under_base_manifest() {
    let _base = pin_base_manifest();
    let CopyRun { flow, execution, .. } = copy_run();
    let admission = &flow.admission;
    let rows = [
        row("loopback.copy.admission.plan_ref", admission.plan.plan_ref.as_str()),
        row(&format!("loopback.copy.admission.{}", admission.plan.decision), admission.receipt_ref.as_str()),
        row(&format!("loopback.copy.execution.{}", execution.decision), execution.receipt_ref),
    ];
    pin_group(COPY_GATED_ROWS, rows);
}

fn execute(fixture: &WorkerFixture) -> JobWorkerExecution {
    execute_worker_delivery(JobWorkerExecuteInput {
        target_registry: &fixture.target,
        storage_root: &fixture.root.join("parity-storage"),
        cache_root: &fixture.root.join("parity-cache"),
        chunk_root: &fixture.root.join("parity-chunks"),
        delivery: &fixture.delivery,
        delivery_log: Some(&fixture.delivery_log),
        admission_receipt_value: &fixture.admission.receipt_value,
        execution_request_value: &fixture.execution_request,
        ledger_root: Some(&fixture.ledger),
    })
    .expect("parity worker execution")
}

#[test]
fn worker_fixture_refs_match_base_capture() {
    let fixture = worker_fixture("parity-worker");
    let rows = [
        row("loopback.worker.job_ref", fixture.installed_job.job_ref.as_str()),
        row("loopback.worker.sync_ref", fixture.sync_ref.as_str()),
    ];
    pin_group(WORKER_ROWS, rows);
}

/// The fixture's admission, execution request and delivery rows.
fn admitted_rows(fixture: &WorkerFixture) -> [(String, String); 3] {
    [
        row("loopback.worker.admission_ref", fixture.admission_ref.as_str()),
        row("loopback.worker.execution_request_ref", fixture.execution_request_ref.as_str()),
        row("loopback.worker.delivery.envelope_ref", fixture.delivery.envelope.envelope_ref.as_str()),
    ]
}

#[test]
fn worker_execution_and_replays_match_base_capture_under_base_manifest() {
    let _base = pin_base_manifest();
    let fixture = worker_fixture("parity-worker");
    let worker = execute(&fixture);
    let request = parse_job_worker_request_value(&fixture.worker_request).expect("worker request");
    let schedule = local_schedule_receipt(&fixture, &request, &worker);
    let no_diagnostics = Vec::<String>::new();
    let pass_input = JobWorkerScheduleReplayInput {
        schedule: &schedule,
        request: &request,
        result: Some(&worker.result),
        expected_stage_order: &fixture.admission.plan.stage_order,
        expected_output_refs: &worker.result.output_refs,
        expected_diagnostics: &no_diagnostics,
    };
    let pass = validate_worker_schedule_replay(pass_input).expect("replay");
    let reordered = fixture.admission.plan.stage_order.iter().rev().cloned().collect::<Vec<_>>();
    let deny = validate_worker_schedule_replay(JobWorkerScheduleReplayInput {
        expected_stage_order: &reordered,
        ..pass_input
    })
    .expect("reordered replay");
    let rows = [
        row(&format!("loopback.worker.result.{}", worker.result.decision), worker.result.result_ref.as_str()),
        row("loopback.worker.receipt_ref", worker.receipt_ref.as_str()),
        row("loopback.worker.schedule.receipt_ref", schedule.receipt_ref.as_str()),
        row(&format!("loopback.worker.replay.{}", pass.decision), pass.replay_ref),
        row(&format!("loopback.worker.replay_reordered.{}", deny.decision), deny.replay_ref),
    ];
    pin_group(WORKER_GATED_ROWS, admitted_rows(&fixture).into_iter().chain(rows));
}
