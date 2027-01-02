//! Loopback execution: the `job-execution-receipt-v1`, its deny form when no admission receipt is
//! readable, and the checks that bind an execution request to its admission receipt.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The admission receipt checks a target-side execution requires before running any stage.
const REQUIRED_ADMISSION_CHECKS: [&str; 8] = [
    "target-closure-present",
    "trellis-topology",
    "executable-artifact-gate",
    "capability-authority-context",
    "resource-profile",
    "sync-evidence-bound",
    "strict-octet-source-gate-bound",
    "no-execution",
];

/// Every ref an execution receipt binds, unsorted.
fn execution_bound_refs<V>(input: &ExecutionReceiptValueInput<'_, V>) -> Vec<String> {
    let mut refs = vec![
        input.request.job_ref.clone(),
        input.request.request_ref.clone(),
        input.request.admission_ref.clone(),
        input.admission.sync_ref.clone(),
        input.admission.plan_ref.clone(),
    ];
    refs.extend(input.admission.closure_refs.iter().cloned());
    refs.extend(input.admission.authority_receipt_refs.iter().cloned());
    refs.extend(input.stage_receipt_refs.iter().cloned());
    refs.extend(input.output_refs.iter().cloned());
    refs.extend(input.run_receipt_refs.iter().cloned());
    refs.extend(input.request.policy_refs.iter().cloned());
    refs.extend(input.request.capability_refs.iter().cloned());
    refs.extend(input.request.resource_refs.iter().cloned());
    refs
}

/// `<stage id receipt>` for each admitted stage in order, pairing the stage receipt at the same
/// position, or `<none>` past the last stage receipt.
fn stage_receipt_values(stage_order: &[String], stage_receipt_refs: &[String]) -> Vec<PackedValue> {
    stage_order
        .iter()
        .enumerate()
        .map(|(index, stage_id)| {
            record("stage", vec![
                string(stage_id),
                optional_ref_value(stage_receipt_refs.get(index).map(String::as_str)),
            ])
        })
        .collect()
}

/// The canonical loopback execution receipt; refuses an unknown decision or a malformed ref.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn execution_receipt_value<V>(input: ExecutionReceiptValueInput<'_, V>) -> Result<PackedValue> {
    validate_decision(input.decision)?;
    validate_refs(input.stage_receipt_refs, "job execution stage receipt ref")?;
    validate_refs(input.output_refs, "job execution output ref")?;
    validate_refs(input.run_receipt_refs, "job execution run receipt ref")?;
    let refs = execution_bound_refs(&input);
    let mut checks = input.checks.to_vec();
    checks.push(("canonical-receipt", "pass"));
    debug_assert!(refs.len() >= 5);
    debug_assert!(!checks.is_empty());
    Ok(record("job-execution-receipt-v1", vec![
        string(molten_preserves_core::schema::JOB_EXECUTION_RECEIPT_SCHEMA),
        record("operation", vec![string("execute-loopback")]),
        record("decision", vec![string(input.decision)]),
        record("job", vec![string(&input.request.job_ref)]),
        record("request", vec![string(&input.request.request_ref)]),
        record("admission", vec![string(&input.request.admission_ref)]),
        record("sync", vec![string(&input.admission.sync_ref)]),
        record("target-peer", vec![string(&input.request.target_peer)]),
        record("closure", vec![refs_sequence(&input.admission.closure_refs)]),
        record("authority", vec![refs_sequence(&input.admission.authority_receipt_refs)]),
        record("stages", vec![sequence(stage_receipt_values(
            &input.admission.stage_order,
            input.stage_receipt_refs,
        ))]),
        record("outputs", vec![refs_sequence(input.output_refs)]),
        record("run", vec![refs_sequence(input.run_receipt_refs)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        record("refs", vec![sorted_refs_value(&refs)]),
        checks_value(&checks),
    ]))
}

/// The deny receipt for an execution request whose admission receipt is missing or unreadable,
/// bound to a local placeholder sync ref derived from the request's admission ref.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn missing_admission_execution_receipt_value(
    request: &ExecutionRequest<impl Sized>,
    diagnostic: &str,
) -> PackedValue {
    let sync_ref = local_ref("missing-execution-sync", molten_preserves_core::view::FieldLabel(&request.admission_ref));
    let mut refs = vec![
        request.job_ref.clone(),
        request.request_ref.clone(),
        request.admission_ref.clone(),
        sync_ref.clone(),
    ];
    refs.extend(request.policy_refs.iter().cloned());
    refs.extend(request.capability_refs.iter().cloned());
    refs.extend(request.resource_refs.iter().cloned());
    let no_refs: [&str; 0] = [];
    debug_assert!(refs.len() >= 4);
    debug_assert!(!sync_ref.is_empty());
    record("job-execution-receipt-v1", vec![
        string(molten_preserves_core::schema::JOB_EXECUTION_RECEIPT_SCHEMA),
        record("operation", vec![string("execute-loopback")]),
        record("decision", vec![string("deny")]),
        record("job", vec![string(&request.job_ref)]),
        record("request", vec![string(&request.request_ref)]),
        record("admission", vec![string(&request.admission_ref)]),
        record("sync", vec![string(&sync_ref)]),
        record("target-peer", vec![string(&request.target_peer)]),
        record("closure", vec![refs_sequence(&no_refs)]),
        record("authority", vec![refs_sequence(&no_refs)]),
        record("stages", vec![sequence(Vec::new())]),
        record("outputs", vec![refs_sequence(&no_refs)]),
        record("run", vec![refs_sequence(&no_refs)]),
        record("diagnostics", vec![sequence(vec![string(diagnostic)])]),
        record("refs", vec![sorted_refs_value(&refs)]),
        checks_value(&[
            ("admission-required", "fail"),
            ("admission-readable", "fail"),
            ("no-stage-execution-on-deny", "pass"),
            ("canonical-receipt", "pass"),
        ]),
    ])
}

/// Evaluate check `name` as `pass` when `is_ok`, otherwise as `fail` with `diagnostic`.
fn evaluate_check(
    (name, is_ok): (&'static str, bool),
    diagnostic: impl FnOnce() -> String,
) -> ((&'static str, &'static str), Option<String>) {
    ((name, status(is_ok)), (!is_ok).then(diagnostic))
}

/// Check that the admission receipt is the one the execution request names, passed, and admits the
/// same job and target peer; each failing check adds its diagnostic.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn check_receipt_bindings<R, A>(
    request: &ExecutionRequest<R>,
    admission: &AdmissionReceipt<A>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<(&'static str, &'static str)>,
) {
    let entries = [
        evaluate_check(("admission-ref-binding", admission.receipt_ref == request.admission_ref), || {
            format!(
                "job execution request admission ref {} does not match receipt {}",
                request.admission_ref, admission.receipt_ref
            )
        }),
        evaluate_check(("admission-pass", admission.decision == "pass"), || {
            format!("job execution admission decision is {}", admission.decision)
        }),
        evaluate_check(("job-ref-binding", admission.job_ref == request.job_ref), || {
            format!("job execution request job {} does not match admission job {}", request.job_ref, admission.job_ref)
        }),
        evaluate_check(("target-peer-binding", admission.target_peer == request.target_peer), || {
            format!(
                "job execution target peer {} does not match admission target peer {}",
                request.target_peer, admission.target_peer
            )
        }),
    ];
    debug_assert_eq!(entries.len(), 4);
    debug_assert!(!request.admission_ref.is_empty());
    for (check, diagnostic) in entries {
        checks.push_item(check);
        if let Some(diagnostic) = diagnostic {
            diagnostics.push_item(diagnostic);
        }
    }
}

/// Check that the admission receipt carries every required target-side check, at least one
/// authority receipt, and a passing resource verdict; each failing check adds its diagnostic.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn check_admission_readiness<V>(
    admission: &AdmissionReceipt<V>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
    checks: &mut impl molten_preserves_core::bounded::VecSink<(&'static str, &'static str)>,
) {
    let has_required_admission_checks = REQUIRED_ADMISSION_CHECKS
        .iter()
        .all(|required| admission.checks.iter().any(|check| check == *required));
    let entries = [
        evaluate_check(("admission-checkset", has_required_admission_checks), || {
            "job execution admission receipt is missing required target-side checks".to_string()
        }),
        evaluate_check(("authority-receipt-binding", !admission.authority_receipt_refs.is_empty()), || {
            "job execution admission has no authority receipt refs".to_string()
        }),
        evaluate_check(("resource-profile-binding", admission.resource_verdict == "pass"), || {
            format!("job execution resource verdict is {}", admission.resource_verdict)
        }),
    ];
    debug_assert_eq!(entries.len(), 3);
    debug_assert!(!admission.receipt_ref.is_empty());
    for (check, diagnostic) in entries {
        checks.push_item(check);
        if let Some(diagnostic) = diagnostic {
            diagnostics.push_item(diagnostic);
        }
    }
}
