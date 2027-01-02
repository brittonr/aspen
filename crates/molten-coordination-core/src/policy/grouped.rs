//! Batched coordination requests: one envelope of requests with per-operation ids and an optional
//! compare-state precondition, applied in order or denied as a whole before any side effect.

use crate::chronology::CoordinationClockPort;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::CommandScreen;

const COORDINATION_BATCH_ENVELOPE_SCHEMA: &str = "molten.coordination.batch-envelope.v1";
const COORDINATION_BATCH_FIELD_COUNT: u64 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlBatchEnvelopeInput {
    pub batch_id_ref: String,
    pub compare_state_ref: Option<String>,
    pub requests: Vec<molten_preserves_core::model::PackedValue>,
    pub policy_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlBatchEnvelope {
    pub batch_ref: String,
    pub batch_id_ref: String,
    pub compare_state_ref: Option<String>,
    pub request_refs: Vec<String>,
    pub requests: Vec<molten_preserves_core::model::PackedValue>,
    pub policy_refs: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlBatchApplyResult {
    pub decision: String,
    pub batch_ref: String,
    pub report: crate::tally::ControlApplyReport,
    pub results: Vec<crate::machine::ControlApplyResult>,
    pub evidence_values: Vec<molten_preserves_core::model::PackedValue>,
}

// r[impl molten.coordination.batched_control_plane_operations]
pub fn control_batch_envelope_value(
    input: &ControlBatchEnvelopeInput,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    crate::refcheck::validate_ref(&input.batch_id_ref, crate::refcheck::FieldLabel("coordination batch id ref"))?;
    crate::refcheck::validate_optional_ref(input.compare_state_ref.as_deref(), "coordination batch compare state ref")?;
    crate::refcheck::validate_refs(&input.policy_refs, "coordination batch policy ref")?;
    validate_batch_requests(&input.requests)?;
    let compare_declared = if input.compare_state_ref.is_some() {
        "pass"
    } else {
        "diagnostic"
    };
    debug_assert!(!input.requests.is_empty());
    debug_assert!(!input.batch_id_ref.is_empty());
    Ok(molten_preserves_core::build::record("coordination-batch-envelope-v1", vec![
        molten_preserves_core::build::string(COORDINATION_BATCH_ENVELOPE_SCHEMA),
        molten_preserves_core::build::record("batch-id", vec![molten_preserves_core::build::string(
            &input.batch_id_ref,
        )]),
        molten_preserves_core::build::record("compare-state", vec![crate::values::optional_ref_value(
            input.compare_state_ref.as_deref(),
        )]),
        molten_preserves_core::build::record("request-refs", vec![crate::values::strings_sequence(&request_refs_for(
            &input.requests,
        ))]),
        molten_preserves_core::build::record("requests", vec![molten_preserves_core::build::sequence(
            input.requests.clone(),
        )]),
        molten_preserves_core::build::record("policy", vec![crate::values::strings_sequence(&input.policy_refs)]),
        molten_preserves_core::build::record("operation-ids", vec![crate::values::strings_sequence(
            &operation_ids_for(&input.requests)?,
        )]),
        crate::values::checks_value(&[
            ("coordination-batch-envelope", "pass"),
            ("per-operation-ids-bound", "pass"),
            ("compare-state-declared", compare_declared),
        ]),
    ]))
}

pub fn parse_control_batch_envelope(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::denial::Result<ControlBatchEnvelope> {
    let fields = crate::values::simple_record(value, "coordination-batch-envelope-v1", COORDINATION_BATCH_FIELD_COUNT)?;
    crate::values::require_schema(
        &fields[0],
        COORDINATION_BATCH_ENVELOPE_SCHEMA,
        crate::refcheck::FieldLabel("coordination batch schema"),
    )?;
    let batch_id_ref = crate::values::record_ref(&fields[1], "batch-id")?;
    let compare_state_ref = crate::values::record_optional_ref(&fields[2], "compare-state")?;
    let request_refs = crate::values::record_ref_sequence(&fields[3], "request-refs")?;
    let requests = crate::values::record_value_sequence(&fields[4], "requests")?;
    let policy_refs = crate::values::record_ref_sequence(&fields[5], "policy")?;
    let operation_ids = crate::values::record_ref_sequence(&fields[6], "operation-ids")?;
    crate::values::require_check(
        &crate::values::parse_checks(&fields[7])?,
        "coordination-batch-envelope",
        crate::refcheck::FieldLabel("coordination batch"),
    )?;
    validate_batch_requests(&requests)?;
    if request_refs_for(&requests) != request_refs {
        return Err(crate::denial::ControlError::Denied(
            "coordination batch request refs do not match embedded requests",
        ));
    }
    if operation_ids_for(&requests)? != operation_ids {
        return Err(crate::denial::ControlError::Denied(
            "coordination batch operation ids do not match embedded requests",
        ));
    }
    debug_assert_eq!(request_refs.len(), requests.len());
    debug_assert_eq!(operation_ids.len(), requests.len());
    Ok(ControlBatchEnvelope {
        batch_ref: crate::values::canonical_hash(value),
        batch_id_ref,
        compare_state_ref,
        request_refs,
        requests,
        policy_refs,
        value: value.clone(),
    })
}

// r[impl molten.coordination.batched_control_plane_operations]
/// Applies every request of a batch in order after a preflight of the compare-state precondition,
/// duplicate operation ids, and each request's admission; any preflight diagnostic denies the whole
/// batch.
pub fn apply_control_batch<C: CoordinationClockPort>(
    runtime: &mut crate::machine::ControlRuntime<C>,
    envelope_value: &molten_preserves_core::model::PackedValue,
    screen: &dyn CommandScreen,
) -> core::result::Result<ControlBatchApplyResult, crate::machine::RuntimeError<C::Error>> {
    let envelope = parse_control_batch_envelope(envelope_value)?;
    let preflight = batch_preflight(runtime, &envelope)?;
    if !preflight.diagnostics.is_empty() {
        return Ok(denied_batch(runtime, envelope, preflight)?);
    }
    let mut evidence_values = vec![envelope.value.clone()];
    let mut results = Vec::with_capacity(envelope.requests.len());
    for request in &envelope.requests {
        results.push(crate::pipeline::apply_control_request(runtime, request, screen)?);
    }
    let decision = if results.iter().all(|result| result.receipt.decision == "pass") {
        "pass"
    } else {
        "deny"
    };
    let receipt_refs = results.iter().map(|result| result.receipt.receipt_ref.clone()).collect::<Vec<_>>();
    let assertion_refs = results
        .iter()
        .flat_map(|result| result.assertions.iter().map(|assertion| assertion.assertion_ref.clone()))
        .collect::<Vec<_>>();
    evidence_values.extend(results.iter().flat_map(|result| result.evidence_values.iter().cloned()));
    let final_state = crate::capture::snapshot_from_state(&runtime.state)?;
    evidence_values.push(final_state.value.clone());
    let (report, report_value) = batch_report(runtime, BatchReportInput {
        decision,
        final_state_ref: &final_state.state_ref,
        receipt_refs: &receipt_refs,
        assertion_refs: &assertion_refs,
        evidence_values: &evidence_values,
    })?;
    evidence_values.push(report_value);
    debug_assert_eq!(results.len(), envelope.requests.len());
    debug_assert_eq!(receipt_refs.len(), results.len());
    Ok(ControlBatchApplyResult {
        decision: decision.to_owned(),
        batch_ref: envelope.batch_ref,
        report,
        results,
        evidence_values,
    })
}

struct BatchReportInput<'a> {
    decision: &'a str,
    final_state_ref: &'a str,
    receipt_refs: &'a [String],
    assertion_refs: &'a [String],
    evidence_values: &'a [molten_preserves_core::model::PackedValue],
}

fn batch_report<C>(
    runtime: &crate::machine::ControlRuntime<C>,
    input: BatchReportInput<'_>,
) -> crate::denial::Result<(crate::tally::ControlApplyReport, molten_preserves_core::model::PackedValue)> {
    let evidence_refs = input.evidence_values.iter().map(crate::values::canonical_hash).collect::<Vec<_>>();
    let report_value = crate::tally::control_apply_report_value(crate::tally::ApplyReportValueInput {
        decision: input.decision,
        manifest_ref: &runtime.manifest.manifest_ref,
        final_state_ref: input.final_state_ref,
        receipt_refs: input.receipt_refs,
        assertion_refs: input.assertion_refs,
        evidence_refs: &evidence_refs,
    })?;
    Ok((crate::tally::parse_control_apply_report(&report_value)?, report_value))
}

struct BatchPreflight {
    snapshot: crate::capture::ControlStateSnapshot,
    diagnostics: Vec<String>,
}

fn batch_preflight<C>(
    runtime: &crate::machine::ControlRuntime<C>,
    envelope: &ControlBatchEnvelope,
) -> crate::denial::Result<BatchPreflight> {
    let snapshot = crate::capture::snapshot_from_state(&runtime.state)?;
    let mut diagnostics = Vec::new();
    if let Some(compare_state_ref) = envelope.compare_state_ref.as_deref()
        && compare_state_ref != snapshot.state_ref
    {
        diagnostics.push(format!(
            "coordination batch compare-state mismatch: expected {compare_state_ref}, current {}",
            snapshot.state_ref
        ));
    }
    let mut operation_ids = alloc::collections::BTreeSet::new();
    diagnostics.reserve(envelope.requests.len());
    for request_value in &envelope.requests {
        let request = crate::petition::parse_control_request(request_value)?;
        if !operation_ids.insert(request.operation_id_ref.clone()) {
            diagnostics.push(format!("duplicate coordination batch operation id {}", request.operation_id_ref));
        }
        crate::gatekeeping::collect_admission_diagnostics(
            &runtime.manifest,
            &runtime.raft,
            &request,
            &mut diagnostics,
        )?;
    }
    debug_assert!(!snapshot.state_ref.is_empty());
    debug_assert!(operation_ids.len() <= envelope.requests.len());
    Ok(BatchPreflight { snapshot, diagnostics })
}

fn denied_batch<C>(
    runtime: &crate::machine::ControlRuntime<C>,
    envelope: ControlBatchEnvelope,
    preflight: BatchPreflight,
) -> crate::denial::Result<ControlBatchApplyResult> {
    let mut evidence_values = vec![envelope.value.clone(), preflight.snapshot.value.clone()];
    let state_ref = &preflight.snapshot.state_ref;
    let (report, report_value) = batch_report(runtime, BatchReportInput {
        decision: "deny",
        final_state_ref: state_ref,
        receipt_refs: &[],
        assertion_refs: &[],
        evidence_values: &evidence_values,
    })?;
    evidence_values.push(report_value);
    Ok(ControlBatchApplyResult {
        decision: "deny".to_owned(),
        batch_ref: envelope.batch_ref,
        report,
        results: Vec::new(),
        evidence_values,
    })
}

fn validate_batch_requests(requests: &[molten_preserves_core::model::PackedValue]) -> crate::denial::Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(
        requests.len(),
        crate::vocab::MAX_COORDINATION_ITEMS,
        "coordination batch requests",
    )?;
    if requests.is_empty() {
        return Err(crate::denial::ControlError::Denied("coordination batch requires at least one request"));
    }
    requests.iter().try_for_each(|request| crate::petition::parse_control_request(request).map(|_| ()))
}

fn request_refs_for(requests: &[molten_preserves_core::model::PackedValue]) -> Vec<String> {
    requests.iter().map(crate::values::canonical_hash).collect()
}

fn operation_ids_for(requests: &[molten_preserves_core::model::PackedValue]) -> crate::denial::Result<Vec<String>> {
    requests
        .iter()
        .map(|request| crate::petition::parse_control_request(request).map(|parsed| parsed.operation_id_ref))
        .collect()
}
