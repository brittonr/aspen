//! Redaction transform receipts: which source became which output under which profile, and
//! whether the transform preserved the evidence gates depend on.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::rules::*;

// These check lists label the path that produced each receipt; every status is the constant `pass`,
// including on denial paths such as `commitment-mismatch` and `cleanup-denied`. The decision field
// carries the outcome.
const GATE_PRESERVING_CHECKS: [&str; 4] = [
    "source-ref-bound",
    "output-ref-bound",
    "marker-ref-bound",
    "semantic-evidence-preserved",
];
const DIAGNOSTIC_ONLY_CHECKS: [&str; 4] = [
    "source-ref-bound",
    "output-ref-bound",
    "marker-ref-bound",
    "diagnostic-only",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionTransformInput {
    pub source_ref: String,
    pub output_ref: String,
    pub policy_refs: Vec<String>,
    pub profile_ref: String,
    pub marker_refs: Vec<String>,
    pub is_gate_preserving: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionTransformReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub source_ref: String,
    pub output_ref: String,
    pub marker_refs: Vec<String>,
    pub is_gate_preserving: bool,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn redaction_transform_receipt_value(input: &RedactionTransformInput) -> Result<PackedValue> {
    validate_ref(&input.source_ref, molten_preserves_core::view::FieldLabel("redaction source ref"))?;
    validate_ref(&input.output_ref, molten_preserves_core::view::FieldLabel("redaction output ref"))?;
    validate_refs(&input.policy_refs, "redaction policy ref")?;
    validate_ref(&input.profile_ref, molten_preserves_core::view::FieldLabel("redaction profile ref"))?;
    validate_refs(&input.marker_refs, "redaction marker ref")?;
    validate_diagnostics(&input.diagnostics, "redaction diagnostics")?;
    let decision = decision_of(&input.diagnostics);
    let checks = if decision == "pass" && input.is_gate_preserving {
        GATE_PRESERVING_CHECKS
    } else {
        DIAGNOSTIC_ONLY_CHECKS
    };
    debug_assert_eq!(decision == "pass", input.diagnostics.is_empty());
    debug_assert!(!input.source_ref.is_empty());
    Ok(record("redaction-transform-receipt-v1", vec![
        string(SECRET_REDACTION_TRANSFORM_RECEIPT_SCHEMA),
        record("decision", vec![string(decision)]),
        record("source", vec![string(&input.source_ref)]),
        record("output", vec![string(&input.output_ref)]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        record("profile", vec![string(&input.profile_ref)]),
        record("markers", vec![refs_sequence(&input.marker_refs)]),
        record("gate-preserving", vec![bool_value(BooleanAtom::from(input.is_gate_preserving))]),
        diagnostics_value(&input.diagnostics),
        checks_value(&checks.map(|name| (name, "pass"))),
    ]))
}

pub fn parse_redaction_transform_receipt(value: &PackedValue) -> Result<RedactionTransformReceipt> {
    let fields = fields_of(value, "redaction-transform-receipt-v1", 10)?;
    require_schema(
        &fields[0],
        SECRET_REDACTION_TRANSFORM_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("redaction transform"),
    )?;
    let decision = read_decision(&fields[1])?;
    let source_ref = read_ref(&fields[2], "source", molten_preserves_core::view::FieldLabel("redaction source"))?;
    let output_ref = read_ref(&fields[3], "output", molten_preserves_core::view::FieldLabel("redaction output"))?;
    let _policy_refs = read_refs(&fields[4], "policy", molten_preserves_core::view::FieldLabel("redaction policy"))?;
    let _profile_ref = read_ref(&fields[5], "profile", molten_preserves_core::view::FieldLabel("redaction profile"))?;
    let marker_refs = read_refs(&fields[6], "markers", molten_preserves_core::view::FieldLabel("redaction markers"))?;
    let is_gate_preserving =
        read_bool(&fields[7], "gate-preserving", molten_preserves_core::view::FieldLabel("redaction gate preserving"))?;
    let diagnostics = read_diagnostics(&fields[8])?;
    let checks = if is_gate_preserving {
        GATE_PRESERVING_CHECKS
    } else {
        DIAGNOSTIC_ONLY_CHECKS
    };
    require_checks(&fields[9], &checks)?;
    debug_assert_eq!(fields.len(), 10);
    debug_assert!(!decision.is_empty());
    Ok(RedactionTransformReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        source_ref,
        output_ref,
        marker_refs,
        is_gate_preserving,
        diagnostics,
        value: value.clone(),
    })
}
