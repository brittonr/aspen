//! The copy case's sync (denied without provenance, installing, then already present), admission
//! and execution loopbacks, and the worker fixture's delivery, schedule receipt and replays.
//!
//! Admission binds the clean Octet gate fixture, whose config and profile hashes cover the bytes of
//! the root `Cargo.toml` and `dylint.toml` read from the working directory. Every row downstream
//! of an admission therefore matches the capture only when those two files are byte-identical to
//! `6c0716b44`, and any later manifest edit (a new workspace member, a dependency bump) moves it.
//! Those rows are pinned by the ignored `*_under_base_manifest` tests; run them with the compiled
//! test binary from a directory holding the base `Cargo.toml` and `dylint.toml`:
//! `<molten lib test binary> --ignored --exact <test>`. The other rows are pinned unconditionally.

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
#[ignore = "pins hash the base root Cargo.toml and dylint.toml through the Octet gate fixture"]
fn copy_admission_and_execution_match_base_capture_under_base_manifest() {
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
#[ignore = "pins hash the base root Cargo.toml and dylint.toml through the Octet gate fixture"]
fn worker_execution_and_replays_match_base_capture_under_base_manifest() {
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
