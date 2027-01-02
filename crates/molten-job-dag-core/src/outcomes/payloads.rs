//! Blob-ref jobs: the preflight decision over a submission, the `job-ref-status-v1` records a run
//! emits, the final receipt checks, and the `job-ref-receipt-v1` with its parser.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const BLOB_REF_RECEIPT_ARITY: u64 = 18;

/// The preflight decision over `submission` and one diagnostic per refused condition, in order:
/// missing policy, provenance, and effect manifest refs, then an unsupported output mode or
/// handler profile.
// r[impl molten.blob_ref_jobs.provenance_policy]
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn blob_ref_preflight<V>(submission: &BlobRefSubmission<V>) -> Result<(Preflight, Vec<String>)> {
    let preflight = Preflight {
        has_policy: !submission.policy_refs.is_empty(),
        has_provenance: !submission.provenance_refs.is_empty(),
        has_effect_manifest: !submission.effect_manifest_refs.is_empty(),
        has_supported_output_mode: submission.output_mode == "chunk-manifest",
        has_supported_handler: submission.handler_profile == "local-echo-v1",
    };
    let notes = [
        (preflight.has_policy, "job ref submission missing policy refs".to_string()),
        (preflight.has_provenance, "job ref submission missing executable provenance refs".to_string()),
        (preflight.has_effect_manifest, "job ref submission missing effect manifest refs".to_string()),
        (
            preflight.has_supported_output_mode,
            format!("unsupported job ref output mode {}", submission.output_mode),
        ),
        (
            preflight.has_supported_handler,
            format!("unsupported job ref handler profile {}", submission.handler_profile),
        ),
    ];
    let mut diagnostics = Vec::new();
    for (is_admitted, note) in notes {
        if !is_admitted {
            push_bounded(&mut diagnostics, note, MAX_JOB_REFS, "job ref diagnostics")?;
        }
    }
    debug_assert!(diagnostics.len() <= 5);
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    Ok((preflight, diagnostics))
}

/// Verification and lifecycle facts recorded in a finished blob-ref receipt's check table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlobRefFinalChecksInput {
    pub preflight: Preflight,
    pub is_content_verified: bool,
    pub has_output: bool,
    pub has_pins: bool,
    pub has_cleanup: bool,
}

/// The checks a finished blob-ref job receipt records, from the preflight decision and what the run
/// verified, produced, pinned, and cleaned up.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn blob_ref_final_checks(input: BlobRefFinalChecksInput) -> [(&'static str, &'static str); 10] {
    [
        ("content-refs-only", "pass"),
        ("no-inline-large-bytes", "pass"),
        ("content-verification-before-run", status(input.is_content_verified)),
        ("provenance-policy", status(input.preflight.has_policy && input.preflight.has_provenance)),
        ("effect-admission-policy", status(input.preflight.has_effect_manifest)),
        ("local-worker-handler", status(input.preflight.has_supported_handler)),
        ("output-content-ref", status(input.has_output)),
        ("retention-pins", status(input.has_pins)),
        ("cleanup-receipts", status(input.has_cleanup)),
        ("job-dag-ref-integration", "pass"),
    ]
}

/// The canonical status of `submission` in `state`; `canonical-status` is appended to `checks`.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn blob_ref_status_value<V>(
    submission: &BlobRefSubmission<V>,
    state: &str,
    output_refs: &[String],
    checks: &[(&str, &str)],
) -> Result<PackedValue> {
    validate_blob_ref_state(state)?;
    validate_refs(output_refs, "job ref status output ref")?;
    let mut refs = vec![submission.submission_ref.clone(), submission.operation_id.clone()];
    push_bounded(&mut refs, submission.executable.content_ref.clone(), MAX_JOB_REFS, "job ref status refs")?;
    extend_cloned_bounded(&mut refs, output_refs, MAX_JOB_REFS, "job ref status refs")?;
    let mut status_checks = checks.to_vec();
    status_checks.push(("canonical-status", "pass"));
    Ok(record("job-ref-status-v1", vec![
        string(molten_preserves_core::schema::JOB_REF_STATUS_SCHEMA),
        record("submission", vec![string(&submission.submission_ref)]),
        record("job-id", vec![string(&submission.job_id)]),
        record("operation-id", vec![string(&submission.operation_id)]),
        record("state", vec![string(state)]),
        record("outputs", vec![refs_sequence(output_refs)]),
        record("refs", vec![sorted_refs_value(&refs)]),
        checks_value(&status_checks),
    ]))
}

/// Every ref a blob-ref job receipt binds, unsorted, denied past `MAX_JOB_REFS`.
fn blob_ref_bound_refs<V>(input: &BlobRefReceiptValueInput<'_, V>) -> Result<Vec<String>> {
    const LABEL: &str = "job ref receipt refs";
    let submission = input.submission;
    let mut refs = vec![
        submission.submission_ref.clone(),
        submission.operation_id.clone(),
        submission.executable.content_ref.clone(),
        submission.context_ref.clone(),
    ];
    for content in &submission.inputs {
        push_bounded(&mut refs, content.content_ref.clone(), MAX_JOB_REFS, LABEL)?;
    }
    let ref_lists: [&[String]; 8] = [
        input.status_refs,
        input.verify_refs,
        input.fetch_refs,
        input.pin_refs,
        input.cleanup_refs,
        &submission.policy_refs,
        &submission.provenance_refs,
        &submission.evidence_refs,
    ];
    for incoming in ref_lists {
        extend_cloned_bounded(&mut refs, incoming, MAX_JOB_REFS, LABEL)?;
    }
    if let Some(output_ref) = input.output_manifest_ref {
        push_bounded(&mut refs, output_ref.to_string(), MAX_JOB_REFS, LABEL)?;
    }
    if let Some(output_ref) = input.output_put_ref {
        push_bounded(&mut refs, output_ref.to_string(), MAX_JOB_REFS, LABEL)?;
    }
    debug_assert!(refs.len() >= 4);
    debug_assert_eq!(refs[0], submission.submission_ref);
    Ok(refs)
}

/// The canonical blob-ref job receipt; refuses an unknown worker decision or a malformed ref.
// r[impl molten.blob_ref_jobs.receipts]
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn blob_ref_receipt_value<V>(input: BlobRefReceiptValueInput<'_, V>) -> Result<PackedValue> {
    validate_worker_decision(input.decision)?;
    validate_refs(input.status_refs, "job ref receipt status ref")?;
    validate_refs(input.verify_refs, "job ref receipt verify ref")?;
    validate_refs(input.fetch_refs, "job ref receipt fetch ref")?;
    validate_refs(input.pin_refs, "job ref receipt pin ref")?;
    validate_refs(input.cleanup_refs, "job ref receipt cleanup ref")?;
    validate_optional_ref(input.output_manifest_ref, "job ref receipt output manifest ref")?;
    validate_optional_ref(input.output_put_ref, "job ref receipt output put ref")?;
    let refs = blob_ref_bound_refs(&input)?;
    let submission = input.submission;
    let input_refs = submission.inputs.iter().map(|content| content.content_ref.clone()).collect::<Vec<_>>();
    let mut checks = input.checks.to_vec();
    checks.push(("canonical-receipt", "pass"));
    debug_assert_eq!(input_refs.len(), submission.inputs.len());
    debug_assert!(!checks.is_empty());
    Ok(record("job-ref-receipt-v1", vec![
        string(molten_preserves_core::schema::JOB_REF_RECEIPT_SCHEMA),
        record("operation", vec![string("blob-ref-worker-execute")]),
        record("decision", vec![string(input.decision)]),
        record("submission", vec![string(&submission.submission_ref)]),
        record("job-id", vec![string(&submission.job_id)]),
        record("operation-id", vec![string(&submission.operation_id)]),
        record("executable", vec![string(&submission.executable.content_ref)]),
        record("inputs", vec![refs_sequence(&input_refs)]),
        record("status", vec![refs_sequence(input.status_refs)]),
        record("verify", vec![refs_sequence(input.verify_refs)]),
        record("fetch", vec![refs_sequence(input.fetch_refs)]),
        record("pins", vec![refs_sequence(input.pin_refs)]),
        record("cleanup", vec![refs_sequence(input.cleanup_refs)]),
        record("output", vec![optional_ref_value(input.output_manifest_ref)]),
        record("output-put", vec![optional_ref_value(input.output_put_ref)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        record("refs", vec![sorted_refs_value(&refs)]),
        checks_value(&checks),
    ]))
}

/// A blob-ref job receipt read as a [`WorkflowReceipt`]: the submission is the request, the job id
/// the job, the output manifest the only output, and the output put the cache entry.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn parse_blob_ref_receipt_value(value: &PackedValue) -> Result<WorkflowReceipt> {
    let fields = top_record(value, "job-ref-receipt-v1", BLOB_REF_RECEIPT_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::JOB_REF_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("job ref receipt"),
    )?;
    let checks = parse_checks(&fields[17])?;
    require_check(&checks, "content-refs-only", molten_preserves_core::view::FieldLabel("job ref receipt"))?;
    require_check(&checks, "no-inline-large-bytes", molten_preserves_core::view::FieldLabel("job ref receipt"))?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(BLOB_REF_RECEIPT_ARITY));
    debug_assert!(checks.len() >= 2);
    Ok(WorkflowReceipt {
        receipt_ref: canonical_hash(value),
        operation: record_string(&fields[1], "operation")?,
        decision: record_string(&fields[2], "decision")?,
        job_ref: Some(record_string(&fields[4], "job-id")?),
        request_ref: Some(record_ref(&fields[3], "submission")?),
        stage_id: None,
        input_refs: record_ref_sequence(&fields[7], "inputs")?,
        output_refs: record_optional_ref(&fields[13], "output")?.into_iter().collect(),
        cache_ref: record_optional_ref(&fields[14], "output-put")?,
        checks,
        value: value.clone(),
    })
}
