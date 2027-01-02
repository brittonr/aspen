//! GC plan gates: one pass-or-deny verdict per admission a retention action needs, built from the
//! admissions [`muster`] reads and assembled in the fixed order [`ladder`] owns.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod ladder;
pub mod muster;

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
use crate::vocab::*;

/// One gate of a GC plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanGate {
    pub name: String,
    pub decision: String,
    pub required_refs: Vec<String>,
    pub admitted_refs: Vec<String>,
    pub diagnostics: Vec<String>,
}

/// A gate before its verdict: it passes without diagnostics when it is optional or admitted
/// at least one reference.
pub struct PlanGateBuildInput<'a> {
    pub name: &'a str,
    pub is_required: bool,
    pub required_refs: &'a [String],
    pub admitted_refs: &'a [String],
    pub diagnostics: Vec<String>,
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn plan_gate(input: PlanGateBuildInput<'_>) -> crate::failure::Result<PlanGate> {
    validate_name(input.name, molten_preserves_core::view::FieldLabel("retention GC plan gate name"))?;
    validate_refs(input.required_refs, "retention GC plan required ref")?;
    validate_refs(input.admitted_refs, "retention GC plan admitted ref")?;
    let is_pass = input.diagnostics.is_empty() && (!input.is_required || !input.admitted_refs.is_empty());
    Ok(PlanGate {
        name: input.name.to_string(),
        decision: pass_or_deny(is_pass).to_string(),
        required_refs: input.required_refs.to_vec(),
        admitted_refs: input.admitted_refs.to_vec(),
        diagnostics: input.diagnostics,
    })
}

/// `<gate <name ..> <decision ..> <required [..]> <admitted [..]> <diagnostics [..]>>`.
pub fn plan_gate_value(input: &PlanGate) -> crate::failure::Result<PackedValue> {
    validate_name(&input.name, molten_preserves_core::view::FieldLabel("retention GC plan gate name"))?;
    validate_decision(&input.decision)?;
    validate_refs(&input.required_refs, "retention GC plan gate required ref")?;
    validate_refs(&input.admitted_refs, "retention GC plan gate admitted ref")?;
    Ok(molten_preserves_core::build::record("gate", vec![
        tagged_text(molten_preserves_core::view::FieldLabel("name"), &input.name),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), &input.decision),
        tagged_texts("required", &input.required_refs),
        tagged_texts("admitted", &input.admitted_refs),
        tagged_texts("diagnostics", &input.diagnostics),
    ]))
}

/// `<gates [<gate ...> ...]>`.
pub fn parse_plan_gates(value: &PackedValue) -> crate::failure::Result<Vec<PlanGate>> {
    let message = "expected retention GC plan gates";
    let [entries] = expect_fields(value, molten_preserves_core::view::FieldLabel("gates"), 1, message)? else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let PackedValue::Sequence(entries) = entries else {
        return Err(crate::failure::KernelError::invalid_harness("expected retention GC plan gate sequence"));
    };
    let mut gates = Vec::new();
    for entry in entries {
        push_bounded(&mut gates, parse_plan_gate(entry)?, MAX_REFS, "retention GC plan gates")?;
    }
    Ok(gates)
}

pub fn parse_plan_gate(value: &PackedValue) -> crate::failure::Result<PlanGate> {
    let message = "expected retention GC plan gate";
    let [name, decision, required, admitted, notes] =
        expect_fields(value, molten_preserves_core::view::FieldLabel("gate"), 5, message)?
    else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let name = record_string(name, "name")?;
    validate_name(&name, molten_preserves_core::view::FieldLabel("retention GC plan gate name"))?;
    let decision = record_string(decision, "decision")?;
    validate_decision(&decision)?;
    let required_refs = record_ref_sequence(required, "required")?;
    let admitted_refs = record_ref_sequence(admitted, "admitted")?;
    let diagnostics = record_string_sequence(notes, "diagnostics")?;
    debug_assert!(!name.is_empty());
    debug_assert!(decision == "pass" || decision == "deny");
    Ok(PlanGate {
        name,
        decision,
        required_refs,
        admitted_refs,
        diagnostics,
    })
}
