pub(super) fn finish_run(
    mut progress: super::handlers::Progress,
    input: super::handlers::FinishInput<'_>,
) -> super::super::Result<super::handlers::BlobRefJobExecution> {
    let (decision, state) = if input.has_preliminary_pass {
        ("pass", "complete")
    } else {
        ("deny", "failed")
    };
    let output_refs = match &input.output {
        Some(output) => std::slice::from_ref(&output.manifest_ref),
        None => &[],
    };
    progress.record(state, output_refs, &[("terminal-status", "pass")])?;
    let status_refs = progress
        .status_values
        .iter()
        .map(crate::codec::canonical_hash)
        .collect::<super::super::Result<Vec<_>>>()?;
    let checks =
        molten_job_dag_core::outcomes::blob_ref_final_checks(molten_job_dag_core::outcomes::BlobRefFinalChecksInput {
            preflight: input.preflight,
            is_content_verified: input.is_content_verified,
            has_output: input.output.is_some(),
            has_pins: !progress.receipts.pin_refs.is_empty(),
            has_cleanup: !input.cleanup_refs.is_empty(),
        });
    let receipt = molten_job_dag_core::outcomes::blob_ref_receipt_value(
        molten_job_dag_core::outcomes::BlobRefReceiptValueInput {
            decision,
            submission: &progress.submission,
            status_refs: &status_refs,
            verify_refs: &progress.receipts.verify_refs,
            fetch_refs: &progress.receipts.fetch_refs,
            pin_refs: &progress.receipts.pin_refs,
            cleanup_refs: &input.cleanup_refs,
            output_manifest_ref: input.output.as_ref().map(|output| output.manifest_ref.as_str()),
            output_put_ref: input.output.as_ref().map(|output| output.put_ref.as_str()),
            diagnostics: &progress.diagnostics,
            checks: &checks,
        },
    )
    .map_err(super::super::bridge::convert::denied)?;
    let receipt_value = super::super::bridge::convert::shell(receipt)?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert_eq!(status_refs.len(), progress.status_values.len());
    if let Some(ledger_root) = input.ledger_root {
        import_artifacts(ledger_root, &progress.status_values, &receipt_value)?;
    }
    Ok(super::handlers::BlobRefJobExecution {
        submission: progress.submission,
        decision: decision.to_string(),
        status_values: progress.status_values,
        output_manifest_ref: input.output.map(|output| output.manifest_ref),
        receipt_ref,
        receipt_value,
        diagnostics: progress.diagnostics,
    })
}

/// Imports every status and then the receipt into the ledger.
fn import_artifacts(
    ledger_root: &super::super::FilePath,
    statuses: &[super::super::IoValue],
    receipt_value: &super::super::IoValue,
) -> super::super::Result<()> {
    for status_value in statuses {
        crate::journal::import_artifact(ledger_root, status_value)?;
    }
    crate::journal::import_artifact(ledger_root, receipt_value)?;
    Ok(())
}
