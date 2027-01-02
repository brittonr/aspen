//! Coordination apply reports: the decision, final state, receipts, assertions, and evidence index
//! of a batch or a run.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlApplyReport {
    pub report_ref: String,
    pub decision: String,
    pub manifest_ref: String,
    pub final_state_ref: String,
    pub receipt_refs: Vec<String>,
    pub assertion_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, Copy)]
pub struct ApplyReportValueInput<'a> {
    pub decision: &'a str,
    pub manifest_ref: &'a str,
    pub final_state_ref: &'a str,
    pub receipt_refs: &'a [String],
    pub assertion_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

pub fn control_apply_report_value(
    input: ApplyReportValueInput<'_>,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    crate::checks::validate_decision(input.decision)?;
    crate::refcheck::validate_ref(
        input.manifest_ref,
        crate::refcheck::FieldLabel("coordination apply report manifest ref"),
    )?;
    crate::refcheck::validate_ref(
        input.final_state_ref,
        crate::refcheck::FieldLabel("coordination apply report state ref"),
    )?;
    crate::refcheck::validate_refs(input.receipt_refs, "coordination apply report receipt ref")?;
    crate::refcheck::validate_refs(input.assertion_refs, "coordination apply report assertion ref")?;
    crate::refcheck::validate_refs(input.evidence_refs, "coordination apply report evidence ref")?;
    debug_assert!(!input.decision.is_empty());
    debug_assert!(!input.manifest_ref.is_empty());
    Ok(molten_preserves_core::build::record("coordination-apply-report-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::COORDINATION_APPLY_REPORT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(input.decision)]),
        molten_preserves_core::build::record("manifest", vec![molten_preserves_core::build::string(
            input.manifest_ref,
        )]),
        molten_preserves_core::build::record("state", vec![molten_preserves_core::build::string(
            input.final_state_ref,
        )]),
        molten_preserves_core::build::record("receipts", vec![crate::values::strings_sequence(input.receipt_refs)]),
        molten_preserves_core::build::record("assertions", vec![crate::values::strings_sequence(input.assertion_refs)]),
        molten_preserves_core::build::record("evidence", vec![crate::values::strings_sequence(input.evidence_refs)]),
        crate::values::checks_value(&[
            ("control-plane-apply-batch", "pass"),
            ("evidence-index-bound", "pass"),
            ("dataspace-observation-only", "pass"),
        ]),
    ]))
}

pub fn parse_control_apply_report(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::denial::Result<ControlApplyReport> {
    let fields = crate::values::simple_record(value, "coordination-apply-report-v1", 8)?;
    crate::values::require_schema(
        &fields[0],
        molten_preserves_core::schema::COORDINATION_APPLY_REPORT_SCHEMA,
        crate::refcheck::FieldLabel("coordination apply report schema"),
    )?;
    let decision = crate::values::record_string(&fields[1], "decision")?;
    crate::checks::validate_decision(&decision)?;
    let manifest_ref = crate::values::record_ref(&fields[2], "manifest")?;
    let final_state_ref = crate::values::record_ref(&fields[3], "state")?;
    let receipt_refs = crate::values::record_ref_sequence(&fields[4], "receipts")?;
    let assertion_refs = crate::values::record_ref_sequence(&fields[5], "assertions")?;
    let evidence_refs = crate::values::record_ref_sequence(&fields[6], "evidence")?;
    crate::values::require_check(
        &crate::values::parse_checks(&fields[7])?,
        "control-plane-apply-batch",
        crate::refcheck::FieldLabel("coordination apply report"),
    )?;
    debug_assert_eq!(fields.len(), 8);
    debug_assert!(!decision.is_empty());
    Ok(ControlApplyReport {
        report_ref: crate::values::canonical_hash(value),
        decision,
        manifest_ref,
        final_state_ref,
        receipt_refs,
        assertion_refs,
        evidence_refs,
        value: value.clone(),
    })
}

/// The report of a deterministic fixture run.
pub(crate) fn fixture_report_value(
    manifest_value: &molten_preserves_core::model::PackedValue,
    final_state_ref: &str,
    receipt_refs: &[String],
    assertion_refs: &[String],
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("coordination-fixture-report-v1", vec![
        molten_preserves_core::build::string("molten.coordination.fixture-report.v1"),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string("pass")]),
        molten_preserves_core::build::record("manifest", vec![molten_preserves_core::build::string(
            crate::values::canonical_hash(manifest_value),
        )]),
        molten_preserves_core::build::record("state", vec![molten_preserves_core::build::string(final_state_ref)]),
        molten_preserves_core::build::record("receipts", vec![crate::values::strings_sequence(receipt_refs)]),
        molten_preserves_core::build::record("assertions", vec![crate::values::strings_sequence(assertion_refs)]),
    ])
}
