//! Transport-neutral sync: the `job-sync-plan-v1` record over an explicit dependency closure and
//! the loopback `job-sync-receipt-v1`.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The canonical sync plan for `request` over the closure roots, the source dependency closure,
/// and the closure refs the target lacks, each written in the given order.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn sync_plan_value<V>(input: SyncPlanValueInput<'_, V>) -> PackedValue {
    record("job-sync-plan-v1", vec![
        string(molten_preserves_core::schema::JOB_SYNC_PLAN_SCHEMA),
        record("request", vec![string(&input.request.request_ref)]),
        record("job", vec![string(&input.request.job_ref)]),
        record("target-peer", vec![string(&input.request.target_peer)]),
        record("roots", vec![refs_sequence(input.root_refs)]),
        record("closure", vec![refs_sequence(input.closure_refs)]),
        record("missing", vec![refs_sequence(input.missing_refs)]),
        record("stages", vec![strings_value(&input.request.stage_ids)]),
        passing_checks(&[
            "dependency-closure",
            "hash-verify-before-install",
            "transport-neutral",
            "no-execution",
            "no-mobile-closures",
        ]),
    ])
}

/// The canonical loopback sync receipt; the install checks pass only when no diagnostic was
/// recorded, and the bound refs are denied past `MAX_JOB_REFS`.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn sync_receipt_value<V>(input: SyncReceiptValueInput<'_, V>) -> Result<PackedValue> {
    const LABEL: &str = "job sync refs";
    let mut refs = input.closure_refs.to_vec();
    extend_cloned_bounded(&mut refs, input.installed_refs, MAX_JOB_REFS, LABEL)?;
    extend_cloned_bounded(&mut refs, input.already_present_refs, MAX_JOB_REFS, LABEL)?;
    extend_cloned_bounded(&mut refs, input.provenance_receipt_refs, MAX_JOB_REFS, LABEL)?;
    push_bounded(&mut refs, input.plan_ref.to_string(), MAX_JOB_REFS, LABEL)?;
    let is_clean = input.diagnostics.is_empty();
    debug_assert!(!refs.is_empty());
    debug_assert_eq!(refs.last().map(String::as_str), Some(input.plan_ref));
    Ok(record("job-sync-receipt-v1", vec![
        string(molten_preserves_core::schema::JOB_SYNC_RECEIPT_SCHEMA),
        record("operation", vec![string("sync-loopback")]),
        record("decision", vec![string(input.decision)]),
        record("job", vec![string(&input.request.job_ref)]),
        record("request", vec![string(&input.request.request_ref)]),
        record("artifact", vec![string(input.plan_ref)]),
        record("installed", vec![refs_sequence(input.installed_refs)]),
        record("already-present", vec![refs_sequence(input.already_present_refs)]),
        record("provenance", vec![refs_sequence(input.provenance_receipt_refs)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        record("refs", vec![sorted_refs_value(&refs)]),
        checks_value(&[
            ("hash-verify-before-install", status(is_clean)),
            ("provenance-before-install", status(is_clean)),
            ("dependency-closure", "pass"),
            ("loopback-transfer", status(is_clean)),
            ("no-execution", "pass"),
            ("no-mobile-closures", "pass"),
            ("canonical-receipt", "pass"),
        ]),
    ]))
}
