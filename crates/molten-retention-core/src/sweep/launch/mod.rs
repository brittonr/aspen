//! GC execution gates: the check a subsystem runs against a stored apply, its receipt, and its
//! tombstone immediately before mutating the object.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod probe;

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
use crate::vocab::*;

/// The mutation a subsystem is about to perform and the apply it cites.
#[derive(Debug, Clone, Copy)]
pub struct GcExecutionGateInput<'a> {
    pub subsystem: &'a str,
    pub action: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub apply_ref: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcExecutionGate {
    pub execution_ref: String,
    pub decision: String,
    pub subsystem: String,
    pub action: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub apply_ref: Option<String>,
    pub plan_ref: Option<String>,
    pub recomputed_plan_ref: Option<String>,
    pub retention_receipt_ref: Option<String>,
    pub tombstone_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// Every field of a `<retention-gc-execute-v1 ...>` record.
pub struct ExecutionGateValueInput<'a> {
    pub decision: &'a str,
    pub subsystem: &'a str,
    pub action: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub apply_ref: Option<&'a str>,
    pub plan_ref: Option<&'a str>,
    pub recomputed_plan_ref: Option<&'a str>,
    pub retention_receipt_ref: Option<&'a str>,
    pub tombstone_ref: Option<&'a str>,
    pub diagnostics: &'a [String],
}

/// Decides whether the cited apply authorizes the mutation; the shell stores the returned gate.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn gate_gc_execution<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &GcExecutionGateInput<'_>,
) -> crate::sweep::StoreResult<GcExecutionGate, S> {
    validate_name(input.subsystem, molten_preserves_core::view::FieldLabel("retention GC execution subsystem"))?;
    validate_action(input.action)?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention GC execution object ref"))?;
    validate_name(input.object_kind, molten_preserves_core::view::FieldLabel("retention GC execution object kind"))?;
    validate_class(input.retention_class)?;
    let mut parts = crate::sweep::launch::probe::execution_gate_parts(store, input)?;
    parts.diagnostics.sort();
    parts.diagnostics.dedup();
    let value = execution_gate_value(&ExecutionGateValueInput {
        decision: pass_or_deny(parts.diagnostics.is_empty()),
        subsystem: input.subsystem,
        action: input.action,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        apply_ref: input.apply_ref,
        plan_ref: parts.plan_ref.as_deref(),
        recomputed_plan_ref: parts.recomputed_plan_ref.as_deref(),
        retention_receipt_ref: parts.retention_receipt_ref.as_deref(),
        tombstone_ref: parts.tombstone_ref.as_deref(),
        diagnostics: &parts.diagnostics,
    })?;
    debug_assert!(!input.object_ref.is_empty());
    debug_assert!(!input.subsystem.is_empty());
    Ok(parse_gc_execution_gate(&value)?)
}

fn validate_execution_gate_value_input(input: &ExecutionGateValueInput<'_>) -> crate::failure::Result<()> {
    validate_decision(input.decision)?;
    validate_name(input.subsystem, molten_preserves_core::view::FieldLabel("retention GC execution subsystem"))?;
    validate_action(input.action)?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention GC execution object ref"))?;
    validate_name(input.object_kind, molten_preserves_core::view::FieldLabel("retention GC execution object kind"))?;
    validate_class(input.retention_class)?;
    require_optional_ref(input.apply_ref, "retention GC execution apply ref")?;
    require_optional_ref(input.plan_ref, "retention GC execution plan ref")?;
    require_optional_ref(input.recomputed_plan_ref, "retention GC execution recomputed plan ref")?;
    require_optional_ref(input.retention_receipt_ref, "retention GC execution receipt ref")?;
    require_optional_ref(input.tombstone_ref, "retention GC execution tombstone ref")
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn execution_gate_value(input: &ExecutionGateValueInput<'_>) -> crate::failure::Result<PackedValue> {
    validate_execution_gate_value_input(input)?;
    let is_plan_unchanged = input.plan_ref.is_some() && input.plan_ref == input.recomputed_plan_ref;
    let is_tombstone_bound = !is_destructive_action(input.action) || input.tombstone_ref.is_some();
    debug_assert!(!input.object_ref.is_empty());
    debug_assert!(!input.decision.is_empty());
    Ok(molten_preserves_core::build::record("retention-gc-execute-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_GC_EXECUTE_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_text(molten_preserves_core::view::FieldLabel("mode"), "execute-gate"),
        tagged_text(molten_preserves_core::view::FieldLabel("subsystem"), input.subsystem),
        tagged_text(molten_preserves_core::view::FieldLabel("action"), input.action),
        object_value(crate::codec::shapes::ObjectIdentity {
            object_ref: input.object_ref,
            object_kind: input.object_kind,
        }),
        tagged_text(molten_preserves_core::view::FieldLabel("class"), input.retention_class),
        tagged_optional_ref("apply", input.apply_ref),
        tagged_optional_ref("plan", input.plan_ref),
        tagged_optional_ref("recomputed-plan", input.recomputed_plan_ref),
        tagged_optional_ref("retention-receipt", input.retention_receipt_ref),
        tagged_optional_ref("tombstone", input.tombstone_ref),
        tagged_texts("diagnostics", input.diagnostics),
        checks_value(&[
            ("apply-ref-required", pass_or_deny(input.apply_ref.is_some())),
            ("apply-decision-pass", pass_or_deny(input.decision == "pass")),
            ("apply-plan-unchanged", pass_or_deny(is_plan_unchanged)),
            ("retention-receipt-bound", pass_or_deny(input.retention_receipt_ref.is_some())),
            ("tombstone-bound", pass_or_deny(is_tombstone_bound)),
            ("execute-gate-is-not-authority", "pass"),
            ("normal-admission-still-required", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_gc_execution_gate(value: &PackedValue) -> crate::failure::Result<GcExecutionGate> {
    let message = "expected <retention-gc-execute-v1 ...>";
    let fields = expect_fields(value, molten_preserves_core::view::FieldLabel("retention-gc-execute-v1"), 14, message)?;
    let (heading, rest) = crate::sweep::parse_heading(fields, &crate::sweep::HeadingSpec {
        artifact: "execution",
        schema: molten_preserves_core::schema::RETENTION_GC_EXECUTE_SCHEMA,
        mode: "execute-gate",
    })?;
    let [apply, plan, recomputed, receipt, tombstone, notes, checks] = rest else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let apply_ref = record_optional_ref(apply, "apply")?;
    let plan_ref = record_optional_ref(plan, "plan")?;
    let recomputed_plan_ref = record_optional_ref(recomputed, "recomputed-plan")?;
    let retention_receipt_ref = record_optional_ref(receipt, "retention-receipt")?;
    let tombstone_ref = record_optional_ref(tombstone, "tombstone")?;
    let diagnostics = record_string_sequence(notes, "diagnostics")?;
    let checks = parse_checks(checks)?;
    require_check(
        &checks,
        "execute-gate-is-not-authority",
        molten_preserves_core::view::FieldLabel("retention GC execution"),
    )?;
    require_check(
        &checks,
        "normal-admission-still-required",
        molten_preserves_core::view::FieldLabel("retention GC execution"),
    )?;
    require_check(
        &checks,
        "remote-clearance-import-still-required",
        molten_preserves_core::view::FieldLabel("retention GC execution"),
    )?;
    debug_assert!(!heading.object_ref.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(GcExecutionGate {
        execution_ref: molten_preserves_core::build::canonical_hash(value),
        decision: heading.decision,
        subsystem: heading.subsystem,
        action: heading.action,
        object_ref: heading.object_ref,
        object_kind: heading.object_kind,
        retention_class: heading.retention_class,
        apply_ref,
        plan_ref,
        recomputed_plan_ref,
        retention_receipt_ref,
        tombstone_ref,
        diagnostics,
        value: value.clone(),
    })
}

/// The stored execution gate under `execution_ref`, which must be the gate's own reference.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn read_gc_execution_gate<S: crate::port::Store + ?Sized>(
    store: &S,
    execution_ref: &str,
) -> crate::sweep::StoreResult<GcExecutionGate, S> {
    require_ref(execution_ref, molten_preserves_core::view::FieldLabel("retention GC execution ref"))?;
    let value = crate::port::fetch(store, crate::port::Directory::GcExecutes, execution_ref)?;
    let gate = parse_gc_execution_gate(&value)?;
    if gate.execution_ref != execution_ref {
        return Err(crate::failure::KernelError::invalid_harness("stored retention GC execution ref mismatch").into());
    }
    Ok(gate)
}
