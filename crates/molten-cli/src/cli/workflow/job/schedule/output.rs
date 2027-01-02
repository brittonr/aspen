use super::*;

fn pass_fail(value: bool) -> &'static str {
    if value { "pass" } else { "fail" }
}

pub(super) fn finalize(input: FinalizeInput<'_>) -> molten::failures::Result<LocalResult> {
    let mut input = input;
    let final_state_value = molten::orchestration::coordination_state_snapshot_value(&input.runtime.state)?;
    let final_state_ref = molten_preserves_core::build::canonical_hash(&final_state_value);
    input.evidence_values.push(final_state_value)?;
    let evidence_refs = input
        .evidence_values
        .as_slice()
        .iter()
        .map(molten_preserves_core::build::canonical_hash)
        .collect::<Vec<_>>();
    let decision = if input.diagnostics.is_empty() { "pass" } else { "deny" };
    let report_value =
        molten::orchestration::coordination_apply_report_value(molten::orchestration::ApplyReportValueInput {
            decision,
            manifest_ref: input.manifest_ref,
            final_state_ref: &final_state_ref,
            receipt_refs: input.receipt_refs.as_slice(),
            assertion_refs: input.assertion_refs.as_slice(),
            evidence_refs: &evidence_refs,
        })?;
    let report_ref = molten_preserves_core::build::canonical_hash(&report_value);
    // The ledger imports coordination reports as `IOValue` artifacts.
    let report_value = molten::codec::iovalue_from_packed(&report_value)?;
    let refs = schedule_refs(&evidence_refs, input.worker);
    let receipt_value = receipt_value(
        &input,
        ReceiptOutcome {
            decision,
            report_ref: &report_ref,
        },
        &refs,
    )?;
    let receipt_ref = molten::codec::canonical_hash(&receipt_value)?;
    debug_assert!(!report_ref.is_empty(), "coordination report_ref must be non-empty");
    debug_assert!(!receipt_ref.is_empty(), "schedule receipt_ref must be non-empty");
    write_outputs(&input, input.evidence_values.as_slice(), &report_value, &receipt_value)?;
    if let Some(ledger_root) = input.input.ledger_root {
        molten::journal::import_artifact(ledger_root, &report_value)?;
        molten::journal::import_artifact(ledger_root, &receipt_value)?;
    }
    Ok(LocalResult {
        decision: decision.to_string(),
        receipt_ref,
        receipt_value,
        worker: input.worker.cloned(),
    })
}

fn schedule_refs(evidence_refs: &[String], worker: Option<&molten::workload::JobWorkerExecution>) -> Vec<String> {
    let mut refs = evidence_refs.to_vec();
    if let Some(worker) = worker {
        refs.push(worker.receipt_ref.clone());
        refs.push(worker.result.result_ref.clone());
    }
    refs
}

struct ReceiptOutcome<'a> {
    decision: &'a str,
    report_ref: &'a str,
}

fn receipt_value(
    input: &FinalizeInput<'_>,
    outcome: ReceiptOutcome<'_>,
    refs: &[String],
) -> molten::failures::Result<preserves::IOValue> {
    let worker_receipt_ref = input.worker.map(|worker| worker.receipt_ref.as_str());
    let result_ref = input.worker.map(|worker| worker.result.result_ref.as_str());
    let token_ref = input.lease.and_then(|lease| lease.token.as_ref()).map(|token| token.token_ref.as_str());
    debug_assert!(!outcome.decision.is_empty(), "receipt outcome decision must be non-empty");
    debug_assert!(!outcome.report_ref.is_empty(), "receipt outcome report_ref must be non-empty");
    molten::workload::job_worker_schedule_receipt_value(molten::workload::WorkerScheduleReceiptValueInput {
        operation: "worker-schedule-local",
        decision: outcome.decision,
        job_ref: &input.request.job_ref,
        request_ref: &input.request.request_ref,
        queue_key: input.input.queue_key,
        lease_key: input.lease_key,
        worker_session: input.input.worker_session,
        coordination_report_ref: outcome.report_ref,
        enqueue_receipt_ref: input.enqueue.map(|result| result.receipt.receipt_ref.as_str()),
        enqueue_duplicate_receipt_ref: input.enqueue_duplicate.map(|result| result.receipt.receipt_ref.as_str()),
        dequeue_receipt_ref: input.dequeue.map(|result| result.receipt.receipt_ref.as_str()),
        lease_receipt_ref: input.lease.map(|result| result.receipt.receipt_ref.as_str()),
        release_receipt_ref: input.release.map(|result| result.receipt.receipt_ref.as_str()),
        token_ref,
        worker_receipt_ref,
        result_ref,
        diagnostics: &input.diagnostics,
        refs,
        checks: &[
            ("duplicate-operation-replay", pass_fail(duplicate_replayed(input))),
            ("lease-checked-before-worker", pass_fail(input.worker.is_some() || !input.diagnostics.is_empty())),
            (
                "worker-result-bound",
                pass_fail(input.worker.is_some_and(|worker| worker.result.decision == "pass")),
            ),
        ],
    })
}

fn duplicate_replayed(input: &FinalizeInput<'_>) -> bool {
    input
        .enqueue_duplicate
        .is_some_and(|duplicate| input.enqueue.is_some_and(|enqueue| duplicate_enqueue_replayed(enqueue, duplicate)))
}

fn write_outputs(
    input: &FinalizeInput<'_>,
    evidence_values: &[Packed],
    report_value: &preserves::IOValue,
    receipt_value: &preserves::IOValue,
) -> molten::failures::Result<()> {
    std::fs::create_dir_all(input.input.out).map_err(molten::failures::Failure::from)?;
    crate::app::shared::io::write_file(
        &input.input.out.join("schedule-receipt.preserves"),
        &molten::codec::to_text(receipt_value)?,
    )?;
    let coordination_out = input.input.out.join("coordination");
    debug_assert!(!evidence_values.is_empty(), "coordination evidence_values must include manifest");
    debug_assert!(input.input.out.join("schedule-receipt.preserves").exists(), "schedule receipt must exist");
    std::fs::create_dir_all(&coordination_out).map_err(molten::failures::Failure::from)?;
    crate::app::shared::io::write_file(
        &coordination_out.join("manifest.preserves"),
        &crate::app::shared::io::packed_text(&evidence_values[0])?,
    )?;
    crate::app::shared::io::write_file(
        &coordination_out.join("report.preserves"),
        &molten::codec::to_text(report_value)?,
    )?;
    let evidence_values = evidence_values
        .iter()
        .map(molten::codec::iovalue_from_packed)
        .collect::<molten::failures::Result<Vec<_>>>()?;
    crate::cli_job::fmt::write_indexed_values(&coordination_out, "evidence", &evidence_values)?;
    write_optional_receipts(input, &coordination_out)
}

fn write_optional_receipts(
    input: &FinalizeInput<'_>,
    coordination_out: &std::path::Path,
) -> molten::failures::Result<()> {
    debug_assert!(!coordination_out.as_os_str().is_empty(), "coordination_out path must be non-empty");
    debug_assert!(coordination_out.exists(), "coordination_out directory must exist before writing receipts");
    for (filename, result) in [
        ("enqueue-receipt.preserves", input.enqueue),
        ("enqueue-duplicate-receipt.preserves", input.enqueue_duplicate),
        ("dequeue-receipt.preserves", input.dequeue),
        ("lease-receipt.preserves", input.lease),
        ("release-receipt.preserves", input.release),
    ] {
        if let Some(result) = result {
            crate::app::shared::io::write_file(
                &coordination_out.join(filename),
                &crate::app::shared::io::packed_text(&result.receipt.value)?,
            )?;
        }
    }
    if let Some(token) = input.lease.and_then(|result| result.token.as_ref()) {
        crate::app::shared::io::write_file(
            &coordination_out.join("fencing-token.preserves"),
            &crate::app::shared::io::packed_text(&token.value)?,
        )?;
    }
    Ok(())
}
