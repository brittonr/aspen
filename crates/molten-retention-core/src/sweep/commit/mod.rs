//! GC applies: a stored plan recomputed, re-admitted, and evaluated before any mutation.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod rerun;

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
use crate::vocab::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcApply {
    pub apply_ref: String,
    pub decision: String,
    pub subsystem: String,
    pub action: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub requester_ref: Option<String>,
    pub plan_ref: String,
    pub recomputed_plan_ref: String,
    pub retention_receipt_ref: Option<String>,
    pub tombstone_ref: Option<String>,
    pub admission_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// What the shell persists for one apply, in this order: the recomputed plan, the evaluation's
/// receipt and then its tombstone (only on a clean recomputation and admission), then the apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcApplyOutcome {
    pub recomputed: crate::sweep::draft::GcPlan,
    pub evaluation: Option<crate::holds::judge::Evaluation>,
    pub apply: GcApply,
}

/// Every field of a `<retention-gc-apply-v1 ...>` record.
pub struct ApplyValueInput<'a> {
    pub decision: &'a str,
    pub subsystem: &'a str,
    pub action: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub requester_ref: Option<&'a str>,
    pub plan_ref: &'a str,
    pub recomputed_plan_ref: &'a str,
    pub retention_receipt_ref: Option<&'a str>,
    pub tombstone_ref: Option<&'a str>,
    pub admission_refs: &'a [String],
    pub diagnostics: &'a [String],
}

/// Recomputes the plan under `plan_ref`, runs the normal destructive admission, and evaluates the
/// object when both are clean.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn apply_gc_plan<S: crate::port::Store + ?Sized>(
    store: &S,
    plan_ref: &str,
) -> crate::sweep::StoreResult<GcApplyOutcome, S> {
    let original = crate::sweep::draft::read_gc_plan(store, plan_ref)?;
    let recomputed = crate::sweep::draft::plan_gc(store, &crate::sweep::draft::GcPlanInput {
        subsystem: &original.subsystem,
        object_ref: &original.object_ref,
        object_kind: &original.object_kind,
        retention_class: &original.retention_class,
        action: &original.action,
        evidence: &original.evidence,
    })?;
    let admission_input = crate::screen::gatekeeper::DestructiveAdmissionInput {
        evidence: &original.evidence,
        object_ref: &original.object_ref,
        object_kind: &original.object_kind,
        retention_class: &original.retention_class,
        action: &original.action,
    };
    let admission = crate::screen::gatekeeper::admit_destructive_evidence(store, &admission_input)?;
    let outcome = crate::sweep::commit::rerun::apply_outcome(store, &original, &recomputed, &admission)?;
    let mut admission_refs = admission.admitted_refs;
    admission_refs.sort();
    admission_refs.dedup();
    let receipt = outcome.evaluation.as_ref().map(|evaluation| evaluation.receipt.receipt_ref.as_str());
    let tombstone = outcome.evaluation.as_ref().and_then(|evaluation| evaluation.tombstone.as_ref());
    let value = apply_value(&ApplyValueInput {
        decision: pass_or_deny(outcome.diagnostics.is_empty()),
        subsystem: &original.subsystem,
        action: &original.action,
        object_ref: &original.object_ref,
        object_kind: &original.object_kind,
        retention_class: &original.retention_class,
        requester_ref: original.requester_ref.as_deref(),
        plan_ref: &original.plan_ref,
        recomputed_plan_ref: &recomputed.plan_ref,
        retention_receipt_ref: receipt,
        tombstone_ref: tombstone.map(|created| created.tombstone_ref.as_str()),
        admission_refs: &admission_refs,
        diagnostics: &outcome.diagnostics,
    })?;
    let apply = parse_gc_apply(&value)?;
    debug_assert_eq!(apply.plan_ref, original.plan_ref);
    debug_assert_eq!(apply.recomputed_plan_ref, recomputed.plan_ref);
    Ok(GcApplyOutcome {
        recomputed,
        evaluation: outcome.evaluation,
        apply,
    })
}

fn validate_apply_value_input(input: &ApplyValueInput<'_>) -> crate::failure::Result<()> {
    validate_decision(input.decision)?;
    validate_name(input.subsystem, molten_preserves_core::view::FieldLabel("retention GC apply subsystem"))?;
    validate_action(input.action)?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention GC apply object ref"))?;
    validate_name(input.object_kind, molten_preserves_core::view::FieldLabel("retention GC apply object kind"))?;
    validate_class(input.retention_class)?;
    require_optional_ref(input.requester_ref, "retention GC apply requester ref")?;
    require_ref(input.plan_ref, molten_preserves_core::view::FieldLabel("retention GC apply plan ref"))?;
    require_ref(
        input.recomputed_plan_ref,
        molten_preserves_core::view::FieldLabel("retention GC apply recomputed plan ref"),
    )?;
    require_optional_ref(input.retention_receipt_ref, "retention GC apply receipt ref")?;
    require_optional_ref(input.tombstone_ref, "retention GC apply tombstone ref")?;
    validate_refs(input.admission_refs, "retention GC apply admission ref")
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn apply_value(input: &ApplyValueInput<'_>) -> crate::failure::Result<PackedValue> {
    validate_apply_value_input(input)?;
    let is_passed = input.decision == "pass";
    let is_tombstone_bound = !is_destructive_action(input.action) || !is_passed || input.tombstone_ref.is_some();
    debug_assert!(!input.plan_ref.is_empty());
    debug_assert!(!input.recomputed_plan_ref.is_empty());
    Ok(molten_preserves_core::build::record("retention-gc-apply-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_GC_APPLY_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_text(molten_preserves_core::view::FieldLabel("mode"), "apply"),
        tagged_text(molten_preserves_core::view::FieldLabel("subsystem"), input.subsystem),
        tagged_text(molten_preserves_core::view::FieldLabel("action"), input.action),
        object_value(crate::codec::shapes::ObjectIdentity {
            object_ref: input.object_ref,
            object_kind: input.object_kind,
        }),
        tagged_text(molten_preserves_core::view::FieldLabel("class"), input.retention_class),
        tagged_optional_ref("requester", input.requester_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("plan"), input.plan_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("recomputed-plan"), input.recomputed_plan_ref),
        tagged_optional_ref("retention-receipt", input.retention_receipt_ref),
        tagged_optional_ref("tombstone", input.tombstone_ref),
        tagged_texts("admission", input.admission_refs),
        tagged_texts("diagnostics", input.diagnostics),
        checks_value(&[
            ("plan-ref-bound", "pass"),
            ("plan-recomputed-before-mutation", "pass"),
            ("plan-unchanged", pass_or_deny(input.plan_ref == input.recomputed_plan_ref)),
            ("plan-decision-pass", pass_or_deny(is_passed)),
            ("normal-admission-run", "pass"),
            ("retention-receipt-bound", pass_or_deny(!is_passed || input.retention_receipt_ref.is_some())),
            ("tombstone-bound", pass_or_deny(is_tombstone_bound)),
            ("deny-before-mutation", pass_or_deny(is_passed || input.retention_receipt_ref.is_none())),
            ("plan-is-not-authority", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_gc_apply(value: &PackedValue) -> crate::failure::Result<GcApply> {
    let message = "expected <retention-gc-apply-v1 ...>";
    let fields = expect_fields(value, molten_preserves_core::view::FieldLabel("retention-gc-apply-v1"), 15, message)?;
    let (heading, rest) = crate::sweep::parse_heading(fields, &crate::sweep::HeadingSpec {
        artifact: "apply",
        schema: molten_preserves_core::schema::RETENTION_GC_APPLY_SCHEMA,
        mode: "apply",
    })?;
    let [
        requester,
        plan,
        recomputed,
        receipt,
        tombstone,
        admission,
        notes,
        checks,
    ] = rest
    else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let requester_ref = record_optional_ref(requester, "requester")?;
    let plan_ref = record_ref(plan, "plan")?;
    let recomputed_plan_ref = record_ref(recomputed, "recomputed-plan")?;
    let retention_receipt_ref = record_optional_ref(receipt, "retention-receipt")?;
    let tombstone_ref = record_optional_ref(tombstone, "tombstone")?;
    let admission_refs = record_ref_sequence(admission, "admission")?;
    let diagnostics = record_string_sequence(notes, "diagnostics")?;
    let checks = parse_checks(checks)?;
    for name in [
        "plan-ref-bound",
        "plan-recomputed-before-mutation",
        "normal-admission-run",
        "plan-is-not-authority",
        "remote-clearance-import-still-required",
    ] {
        require_check(&checks, name, molten_preserves_core::view::FieldLabel("retention GC apply"))?;
    }
    debug_assert!(!plan_ref.is_empty());
    debug_assert!(!recomputed_plan_ref.is_empty());
    Ok(GcApply {
        apply_ref: molten_preserves_core::build::canonical_hash(value),
        decision: heading.decision,
        subsystem: heading.subsystem,
        action: heading.action,
        object_ref: heading.object_ref,
        object_kind: heading.object_kind,
        retention_class: heading.retention_class,
        requester_ref,
        plan_ref,
        recomputed_plan_ref,
        retention_receipt_ref,
        tombstone_ref,
        admission_refs,
        diagnostics,
        value: value.clone(),
    })
}

/// The stored apply under `apply_ref`, which must be the apply's own reference.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn read_gc_apply<S: crate::port::Store + ?Sized>(
    store: &S,
    apply_ref: &str,
) -> crate::sweep::StoreResult<GcApply, S> {
    require_ref(apply_ref, molten_preserves_core::view::FieldLabel("retention GC apply ref"))?;
    let value = crate::port::fetch(store, crate::port::Directory::GcApplies, apply_ref)?;
    let apply = parse_gc_apply(&value)?;
    if apply.apply_ref != apply_ref {
        return Err(crate::failure::KernelError::invalid_harness("stored retention GC apply ref mismatch").into());
    }
    Ok(apply)
}
