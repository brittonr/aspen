//! GC audits: the record that links an execution gate back to its apply, plan, receipt, and
//! tombstone, and denies when any link is missing, failed, or out of scope.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod links;

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
use crate::vocab::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcAudit {
    pub audit_ref: String,
    pub decision: String,
    pub subsystem: String,
    pub action: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub plan_ref: Option<String>,
    pub plan_decision: String,
    pub apply_ref: Option<String>,
    pub apply_decision: String,
    pub execution_ref: String,
    pub execution_decision: String,
    pub retention_receipt_ref: Option<String>,
    pub retention_receipt_decision: String,
    pub tombstone_ref: Option<String>,
    pub tombstone_status: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// Every field of a `<retention-gc-audit-v1 ...>` record.
pub struct AuditValueInput<'a> {
    pub decision: &'a str,
    pub subsystem: &'a str,
    pub action: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub plan_ref: Option<&'a str>,
    pub plan_decision: &'a str,
    pub apply_ref: Option<&'a str>,
    pub apply_decision: &'a str,
    pub execution_ref: &'a str,
    pub execution_decision: &'a str,
    pub retention_receipt_ref: Option<&'a str>,
    pub retention_receipt_decision: &'a str,
    pub tombstone_ref: Option<&'a str>,
    pub tombstone_status: &'a str,
    pub diagnostics: &'a [String],
}

/// Audits the stored execution gate under `execution_ref`; every linked artifact must be readable.
/// The shell stores the returned audit.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn audit_gc_execution<S: crate::port::Store + ?Sized>(
    store: &S,
    execution_ref: &str,
) -> crate::sweep::StoreResult<GcAudit, S> {
    let execution = crate::sweep::launch::read_gc_execution_gate(store, execution_ref)?;
    let facts = crate::sweep::trail::links::audit_facts(store, &execution)?;
    let value = audit_value(&AuditValueInput {
        decision: pass_or_deny(facts.diagnostics.is_empty()),
        subsystem: &execution.subsystem,
        action: &execution.action,
        object_ref: &execution.object_ref,
        object_kind: &execution.object_kind,
        retention_class: &execution.retention_class,
        plan_ref: facts.plan_ref.as_deref(),
        plan_decision: &facts.plan_decision,
        apply_ref: execution.apply_ref.as_deref(),
        apply_decision: &facts.apply_decision,
        execution_ref: &execution.execution_ref,
        execution_decision: &execution.decision,
        retention_receipt_ref: execution.retention_receipt_ref.as_deref(),
        retention_receipt_decision: &facts.retention_receipt_decision,
        tombstone_ref: execution.tombstone_ref.as_deref(),
        tombstone_status: &facts.tombstone_status,
        diagnostics: &facts.diagnostics,
    })?;
    debug_assert!(!execution.execution_ref.is_empty());
    debug_assert!(!facts.apply_decision.is_empty());
    Ok(parse_gc_audit(&value)?)
}

fn validate_audit_value_input(input: &AuditValueInput<'_>) -> crate::failure::Result<()> {
    validate_decision(input.decision)?;
    validate_name(input.subsystem, molten_preserves_core::view::FieldLabel("retention GC audit subsystem"))?;
    validate_action(input.action)?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention GC audit object ref"))?;
    validate_name(input.object_kind, molten_preserves_core::view::FieldLabel("retention GC audit object kind"))?;
    validate_class(input.retention_class)?;
    require_optional_ref(input.plan_ref, "retention GC audit plan ref")?;
    validate_audit_step_status(
        input.plan_decision,
        molten_preserves_core::view::FieldLabel("retention GC audit plan decision"),
    )?;
    require_optional_ref(input.apply_ref, "retention GC audit apply ref")?;
    validate_audit_step_status(
        input.apply_decision,
        molten_preserves_core::view::FieldLabel("retention GC audit apply decision"),
    )?;
    require_ref(input.execution_ref, molten_preserves_core::view::FieldLabel("retention GC audit execution ref"))?;
    validate_decision(input.execution_decision)?;
    require_optional_ref(input.retention_receipt_ref, "retention GC audit receipt ref")?;
    validate_audit_step_status(
        input.retention_receipt_decision,
        molten_preserves_core::view::FieldLabel("retention GC audit receipt decision"),
    )?;
    require_optional_ref(input.tombstone_ref, "retention GC audit tombstone ref")?;
    validate_audit_step_status(
        input.tombstone_status,
        molten_preserves_core::view::FieldLabel("retention GC audit tombstone status"),
    )?;
    debug_assert!(!input.execution_ref.is_empty());
    debug_assert!(!input.object_ref.is_empty());
    Ok(())
}

/// `<label <none|some ref> "status">`.
fn linked(label: molten_preserves_core::view::FieldLabel<'_>, reference: Option<&str>, status: &str) -> PackedValue {
    molten_preserves_core::build::record(label.as_str(), vec![
        molten_preserves_core::build::optional_ref_value(reference),
        molten_preserves_core::build::string(status),
    ])
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn audit_value(input: &AuditValueInput<'_>) -> crate::failure::Result<PackedValue> {
    validate_audit_value_input(input)?;
    let is_tombstone_bound = !is_destructive_action(input.action) || input.tombstone_ref.is_some();
    debug_assert!(!input.execution_ref.is_empty());
    debug_assert!(!input.subsystem.is_empty());
    Ok(molten_preserves_core::build::record("retention-gc-audit-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_GC_AUDIT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_text(molten_preserves_core::view::FieldLabel("mode"), "audit"),
        tagged_text(molten_preserves_core::view::FieldLabel("subsystem"), input.subsystem),
        tagged_text(molten_preserves_core::view::FieldLabel("action"), input.action),
        object_value(crate::codec::shapes::ObjectIdentity {
            object_ref: input.object_ref,
            object_kind: input.object_kind,
        }),
        tagged_text(molten_preserves_core::view::FieldLabel("class"), input.retention_class),
        linked(molten_preserves_core::view::FieldLabel("plan"), input.plan_ref, input.plan_decision),
        linked(molten_preserves_core::view::FieldLabel("apply"), input.apply_ref, input.apply_decision),
        molten_preserves_core::build::record("execution", vec![
            molten_preserves_core::build::string(input.execution_ref),
            molten_preserves_core::build::string(input.execution_decision),
        ]),
        linked(
            molten_preserves_core::view::FieldLabel("retention-receipt"),
            input.retention_receipt_ref,
            input.retention_receipt_decision,
        ),
        linked(molten_preserves_core::view::FieldLabel("tombstone"), input.tombstone_ref, input.tombstone_status),
        tagged_texts("diagnostics", input.diagnostics),
        checks_value(&[
            ("audit-is-not-authority", "pass"),
            ("plan-link-bound", pass_or_deny(input.plan_ref.is_some())),
            ("apply-link-bound", pass_or_deny(input.apply_ref.is_some())),
            ("execution-link-bound", "pass"),
            ("retention-receipt-link-bound", pass_or_deny(input.retention_receipt_ref.is_some())),
            ("tombstone-link-bound", pass_or_deny(is_tombstone_bound)),
            ("normal-admission-still-required", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ]))
}

/// `<execution "blake3:..." "pass|deny">`.
fn parse_execution_link(value: &PackedValue) -> crate::failure::Result<(String, String)> {
    let message = "expected retention GC audit execution record";
    let [reference, decision] = expect_fields(value, molten_preserves_core::view::FieldLabel("execution"), 2, message)?
    else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let execution_ref = required_string(reference, "retention GC audit execution ref")?;
    require_ref(&execution_ref, molten_preserves_core::view::FieldLabel("retention GC audit execution ref"))?;
    let execution_decision = required_string(decision, "retention GC audit execution decision")?;
    validate_decision(&execution_decision)?;
    Ok((execution_ref, execution_decision))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_gc_audit(value: &PackedValue) -> crate::failure::Result<GcAudit> {
    let message = "expected <retention-gc-audit-v1 ...>";
    let fields = expect_fields(value, molten_preserves_core::view::FieldLabel("retention-gc-audit-v1"), 14, message)?;
    let (heading, rest) = crate::sweep::parse_heading(fields, &crate::sweep::HeadingSpec {
        artifact: "audit",
        schema: molten_preserves_core::schema::RETENTION_GC_AUDIT_SCHEMA,
        mode: "audit",
    })?;
    let [plan, apply, execution, receipt, tombstone, notes, checks] = rest else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let (plan_ref, plan_decision) = record_optional_ref_with_status(plan, "plan")?;
    let (apply_ref, apply_decision) = record_optional_ref_with_status(apply, "apply")?;
    let (execution_ref, execution_decision) = parse_execution_link(execution)?;
    let (retention_receipt_ref, retention_receipt_decision) =
        record_optional_ref_with_status(receipt, "retention-receipt")?;
    let (tombstone_ref, tombstone_status) = record_optional_ref_with_status(tombstone, "tombstone")?;
    let diagnostics = record_string_sequence(notes, "diagnostics")?;
    let checks = parse_checks(checks)?;
    require_check(&checks, "audit-is-not-authority", molten_preserves_core::view::FieldLabel("retention GC audit"))?;
    require_check(
        &checks,
        "normal-admission-still-required",
        molten_preserves_core::view::FieldLabel("retention GC audit"),
    )?;
    require_check(
        &checks,
        "remote-clearance-import-still-required",
        molten_preserves_core::view::FieldLabel("retention GC audit"),
    )?;
    debug_assert!(!execution_ref.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(GcAudit {
        audit_ref: molten_preserves_core::build::canonical_hash(value),
        decision: heading.decision,
        subsystem: heading.subsystem,
        action: heading.action,
        object_ref: heading.object_ref,
        object_kind: heading.object_kind,
        retention_class: heading.retention_class,
        plan_ref,
        plan_decision,
        apply_ref,
        apply_decision,
        execution_ref,
        execution_decision,
        retention_receipt_ref,
        retention_receipt_decision,
        tombstone_ref,
        tombstone_status,
        diagnostics,
        value: value.clone(),
    })
}

/// The stored audit under `audit_ref`, which must be the audit's own reference.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn read_gc_audit<S: crate::port::Store + ?Sized>(
    store: &S,
    audit_ref: &str,
) -> crate::sweep::StoreResult<GcAudit, S> {
    require_ref(audit_ref, molten_preserves_core::view::FieldLabel("retention GC audit ref"))?;
    let value = crate::port::fetch(store, crate::port::Directory::GcAudits, audit_ref)?;
    let audit = parse_gc_audit(&value)?;
    if audit.audit_ref != audit_ref {
        return Err(crate::failure::KernelError::invalid_harness("stored retention GC audit ref mismatch").into());
    }
    Ok(audit)
}
