//! GC plans: the dry-run record of every gate a retention action must pass before any mutation.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

/// The object, action, and destructive evidence a GC plan is computed for.
#[derive(Debug, Clone, Copy)]
pub struct GcPlanInput<'a> {
    pub subsystem: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub evidence: &'a crate::screen::dossier::DestructiveEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcPlan {
    pub plan_ref: String,
    pub decision: String,
    pub subsystem: String,
    pub action: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub requester_ref: Option<String>,
    pub index_ref: String,
    pub evidence: crate::screen::dossier::DestructiveEvidence,
    pub gates: Vec<crate::sweep::barrier::PlanGate>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// Every field of a `<retention-gc-plan-v1 ...>` record.
pub struct GcPlanValueInput<'a> {
    pub decision: &'a str,
    pub subsystem: &'a str,
    pub action: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub requester_ref: Option<&'a str>,
    pub index: &'a crate::holds::reach::ReferenceIndex,
    pub evidence_value: &'a PackedValue,
    pub gates: &'a [crate::sweep::barrier::PlanGate],
    pub diagnostics: &'a [String],
}

fn validate_gc_plan_input(input: &GcPlanInput<'_>) -> crate::failure::Result<()> {
    validate_name(input.subsystem, molten_preserves_core::view::FieldLabel("retention GC plan subsystem"))?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention GC plan object ref"))?;
    validate_name(input.object_kind, molten_preserves_core::view::FieldLabel("retention GC plan object kind"))?;
    validate_class(input.retention_class)?;
    validate_action(input.action)?;
    crate::screen::dossier::validate_destructive_evidence(input.evidence)
}

/// Computes the dry-run plan for `input`; the shell stores the returned plan under its reference.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn plan_gc<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &GcPlanInput<'_>,
) -> crate::sweep::StoreResult<GcPlan, S> {
    validate_gc_plan_input(input)?;
    let index = crate::holds::reach::reference_index_for_object(store, &crate::holds::reach::IndexQuery {
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retained_refs: &input.evidence.retained_refs,
        remote_refs: &input.evidence.remote_refs,
        is_complete: input.evidence.is_reference_index_complete,
    })?;
    let gate_inputs = crate::sweep::barrier::muster::gate_inputs(store, input)?;
    let gates = crate::sweep::barrier::ladder::plan_gates(&gate_inputs, &index)?;
    let mut diagnostics = Vec::new();
    for gate in &gates {
        extend_bounded(
            &mut diagnostics,
            gate.diagnostics.iter().cloned(),
            MAX_DIAGNOSTICS,
            "retention GC plan diagnostics",
        )?;
    }
    diagnostics.sort();
    diagnostics.dedup();
    let is_pass = gates.iter().all(|gate| gate.decision == "pass") && diagnostics.is_empty();
    let evidence_value = crate::screen::dossier::destructive_evidence_value(input.evidence)?;
    let value = gc_plan_value(&GcPlanValueInput {
        decision: pass_or_deny(is_pass),
        subsystem: input.subsystem,
        action: input.action,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        requester_ref: input.evidence.requester_ref.as_deref(),
        index: &index,
        evidence_value: &evidence_value,
        gates: &gates,
        diagnostics: &diagnostics,
    })?;
    debug_assert!(!gates.is_empty());
    debug_assert_eq!(index.object_ref, input.object_ref);
    Ok(parse_gc_plan(&value)?)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn gc_plan_value(input: &GcPlanValueInput<'_>) -> crate::failure::Result<PackedValue> {
    validate_decision(input.decision)?;
    validate_name(input.subsystem, molten_preserves_core::view::FieldLabel("retention GC plan subsystem"))?;
    validate_action(input.action)?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention GC plan object ref"))?;
    validate_name(input.object_kind, molten_preserves_core::view::FieldLabel("retention GC plan object kind"))?;
    validate_class(input.retention_class)?;
    require_optional_ref(input.requester_ref, "retention GC plan requester ref")?;
    crate::screen::dossier::parse_destructive_evidence(input.evidence_value)?;
    let gate_values = input
        .gates
        .iter()
        .map(crate::sweep::barrier::plan_gate_value)
        .collect::<crate::failure::Result<Vec<_>>>()?;
    debug_assert_eq!(gate_values.len(), input.gates.len());
    debug_assert!(!input.object_ref.is_empty());
    Ok(molten_preserves_core::build::record("retention-gc-plan-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_GC_PLAN_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_text(molten_preserves_core::view::FieldLabel("mode"), "dry-run"),
        tagged_text(molten_preserves_core::view::FieldLabel("subsystem"), input.subsystem),
        tagged_text(molten_preserves_core::view::FieldLabel("action"), input.action),
        object_value(crate::codec::shapes::ObjectIdentity {
            object_ref: input.object_ref,
            object_kind: input.object_kind,
        }),
        tagged_text(molten_preserves_core::view::FieldLabel("class"), input.retention_class),
        tagged_optional_ref("requester", input.requester_ref),
        molten_preserves_core::build::record("index", vec![
            molten_preserves_core::build::string(&input.index.index_ref),
            input.index.value.clone(),
        ]),
        tagged("retention-evidence", input.evidence_value.clone()),
        tagged("gates", molten_preserves_core::build::sequence(gate_values)),
        tagged_texts("diagnostics", input.diagnostics),
        checks_value(&[
            ("canonical-ref-binding", "pass"),
            ("dry-run-only", "pass"),
            ("no-retention-receipt-written", "pass"),
            ("no-tombstone-written", "pass"),
            ("plan-is-not-authority", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ]))
}

fn denial(message: &str) -> crate::failure::KernelError {
    crate::failure::KernelError::invalid_harness(message)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_gc_plan(value: &PackedValue) -> crate::failure::Result<GcPlan> {
    let message = "expected <retention-gc-plan-v1 ...>";
    let fields = expect_fields(value, molten_preserves_core::view::FieldLabel("retention-gc-plan-v1"), 13, message)?;
    let (heading, rest) = crate::sweep::parse_heading(fields, &crate::sweep::HeadingSpec {
        artifact: "plan",
        schema: molten_preserves_core::schema::RETENTION_GC_PLAN_SCHEMA,
        mode: "dry-run",
    })?;
    let [requester, index, evidence, gates, notes, checks] = rest else {
        return Err(denial(message));
    };
    let requester_ref = record_optional_ref(requester, "requester")?;
    let index = parse_embedded_reference_index(index)?;
    if index.object_ref != heading.object_ref || index.object_kind != heading.object_kind {
        return Err(denial("retention GC plan index scope mismatch"));
    }
    let evidence = parse_embedded_destructive_evidence(evidence)?;
    if requester_ref != evidence.requester_ref {
        return Err(denial("retention GC plan requester evidence mismatch"));
    }
    let gates = crate::sweep::barrier::parse_plan_gates(gates)?;
    let diagnostics = record_string_sequence(notes, "diagnostics")?;
    let checks = parse_checks(checks)?;
    require_check(&checks, "dry-run-only", molten_preserves_core::view::FieldLabel("retention GC plan"))?;
    require_check(&checks, "plan-is-not-authority", molten_preserves_core::view::FieldLabel("retention GC plan"))?;
    require_check(
        &checks,
        "remote-clearance-import-still-required",
        molten_preserves_core::view::FieldLabel("retention GC plan"),
    )?;
    debug_assert_eq!(index.object_ref, heading.object_ref);
    debug_assert_eq!(requester_ref, evidence.requester_ref);
    Ok(GcPlan {
        plan_ref: molten_preserves_core::build::canonical_hash(value),
        decision: heading.decision,
        subsystem: heading.subsystem,
        action: heading.action,
        object_ref: heading.object_ref,
        object_kind: heading.object_kind,
        retention_class: heading.retention_class,
        requester_ref,
        index_ref: index.index_ref,
        evidence,
        gates,
        diagnostics,
        value: value.clone(),
    })
}

/// `<index "blake3:..." <retention-index-v1 ...>>` whose reference is the embedded index's own.
pub fn parse_embedded_reference_index(
    value: &PackedValue,
) -> crate::failure::Result<crate::holds::reach::ReferenceIndex> {
    let message = "expected embedded retention index";
    let [reference, embedded] = expect_fields(value, molten_preserves_core::view::FieldLabel("index"), 2, message)?
    else {
        return Err(denial(message));
    };
    let index_ref = required_string(reference, "embedded retention index ref")?;
    require_ref(&index_ref, molten_preserves_core::view::FieldLabel("embedded retention index ref"))?;
    let index = crate::holds::reach::parse_reference_index(embedded)?;
    if index.index_ref != index_ref {
        return Err(denial("embedded retention index ref mismatch"));
    }
    Ok(index)
}

/// `<retention-evidence <retention-evidence-summary-v1 ...>>`.
pub fn parse_embedded_destructive_evidence(
    value: &PackedValue,
) -> crate::failure::Result<crate::screen::dossier::DestructiveEvidence> {
    let message = "expected embedded retention evidence summary";
    let [summary] = expect_fields(value, molten_preserves_core::view::FieldLabel("retention-evidence"), 1, message)?
    else {
        return Err(denial(message));
    };
    crate::screen::dossier::parse_destructive_evidence(summary)
}

/// The stored plan under `plan_ref`, which must be the plan's own reference.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn read_gc_plan<S: crate::port::Store + ?Sized>(store: &S, plan_ref: &str) -> crate::sweep::StoreResult<GcPlan, S> {
    require_ref(plan_ref, molten_preserves_core::view::FieldLabel("retention GC plan ref"))?;
    let value = crate::port::fetch(store, crate::port::Directory::GcPlans, plan_ref)?;
    let plan = parse_gc_plan(&value)?;
    if plan.plan_ref != plan_ref {
        return Err(denial("stored retention GC plan ref mismatch").into());
    }
    Ok(plan)
}
