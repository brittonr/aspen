//! The fixed gate order of a GC plan: requester, policy, authority, supporting evidence, reference
//! index, local retention, remote GC, remote clearance, and the evidence-only boundary.

use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::sweep::barrier::*;
use crate::vocab::*;

const GATES: &str = "retention GC plan gates";

fn push_gate(
    gates: &mut impl molten_preserves_core::bounded::VecSink<PlanGate>,
    gate: PlanGate,
) -> crate::failure::Result<()> {
    push_bounded(gates, gate, MAX_REFS, GATES)
}

/// `base` plus every note whose flag is set, sorted and deduplicated.
fn sorted_notes(base: &[String], notes: &[(bool, &str)], label: &str) -> crate::failure::Result<Vec<String>> {
    let mut diagnostics = base.to_vec();
    for (is_emitted, note) in notes {
        if *is_emitted {
            push_note(&mut diagnostics, *note, label)?;
        }
    }
    diagnostics.sort();
    diagnostics.dedup();
    Ok(diagnostics)
}

/// The admission diagnostics of one gate, plus `note` when its evidence is missing.
fn notes_with_missing(base: &[String], is_missing: bool, note: &str) -> crate::failure::Result<Vec<String>> {
    sorted_notes(base, &[(is_missing, note)], "retention GC plan gate diagnostics")
}

/// The plan's gates, in their fixed order.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn plan_gates(
    inputs: &crate::sweep::barrier::muster::GateInputs<'_>,
    index: &crate::holds::reach::ReferenceIndex,
) -> crate::failure::Result<Vec<PlanGate>> {
    let mut gates = Vec::new();
    push_access_gates(&mut gates, inputs)?;
    push_index_gates(&mut gates, inputs, index)?;
    push_external_gates(&mut gates, inputs)?;
    Ok(gates)
}

fn push_access_gates(
    gates: &mut impl molten_preserves_core::bounded::VecSink<PlanGate>,
    inputs: &crate::sweep::barrier::muster::GateInputs<'_>,
) -> crate::failure::Result<()> {
    let evidence = inputs.input.evidence;
    let admissions = &inputs.admissions;
    let is_destructive = is_destructive_action(inputs.input.action);
    push_gate(gates, requester_gate(evidence.requester_ref.as_deref())?)?;
    push_gate(
        gates,
        plan_gate(PlanGateBuildInput {
            name: "policy",
            is_required: true,
            required_refs: &evidence.policy_refs,
            admitted_refs: &admissions.policy.admitted_refs,
            diagnostics: notes_with_missing(
                &admissions.policy.diagnostics,
                evidence.policy_refs.is_empty(),
                "retention-policy-missing",
            )?,
        })?,
    )?;
    push_gate(
        gates,
        plan_gate(PlanGateBuildInput {
            name: "authority",
            is_required: is_destructive,
            required_refs: &evidence.authority_refs,
            admitted_refs: &admissions.authority.admitted_refs,
            diagnostics: notes_with_missing(
                &admissions.authority.diagnostics,
                is_destructive && evidence.authority_refs.is_empty(),
                "delete-authority-missing",
            )?,
        })?,
    )?;
    push_gate(
        gates,
        plan_gate(PlanGateBuildInput {
            name: "supporting-evidence",
            is_required: is_destructive,
            required_refs: &evidence.evidence_refs,
            admitted_refs: &admissions.supporting.admitted_refs,
            diagnostics: notes_with_missing(
                &admissions.supporting.diagnostics,
                is_destructive && evidence.evidence_refs.is_empty(),
                "retention-evidence-missing",
            )?,
        })?,
    )
}

fn push_index_gates(
    gates: &mut impl molten_preserves_core::bounded::VecSink<PlanGate>,
    inputs: &crate::sweep::barrier::muster::GateInputs<'_>,
    index: &crate::holds::reach::ReferenceIndex,
) -> crate::failure::Result<()> {
    let evidence = inputs.input.evidence;
    let is_complete = evidence.is_reference_index_complete;
    let diagnostics = sorted_notes(
        &inputs.admissions.reference_index.diagnostics,
        &[
            (!is_complete, "incomplete-reference-proof"),
            (is_complete && evidence.reference_index_refs.is_empty(), "reference-index-evidence-missing"),
        ],
        "retention GC plan reference-index diagnostics",
    )?;
    push_gate(
        gates,
        plan_gate(PlanGateBuildInput {
            name: "reference-index",
            is_required: is_complete,
            required_refs: &evidence.reference_index_refs,
            admitted_refs: &inputs.admissions.reference_index.admitted_refs,
            diagnostics,
        })?,
    )?;
    push_gate(gates, local_gate(inputs, index)?)
}

fn push_external_gates(
    gates: &mut impl molten_preserves_core::bounded::VecSink<PlanGate>,
    inputs: &crate::sweep::barrier::muster::GateInputs<'_>,
) -> crate::failure::Result<()> {
    let evidence = inputs.input.evidence;
    let is_destructive = is_destructive_action(inputs.input.action);
    let has_remotes = !evidence.remote_refs.is_empty();
    let has_peers = !evidence.remote_peer_refs.is_empty();
    let is_clearance_missing = evidence.remote_clearance_refs.is_empty();
    push_gate(
        gates,
        plan_gate(PlanGateBuildInput {
            name: "remote-gc",
            is_required: is_destructive && has_remotes,
            required_refs: &evidence.remote_gc_refs,
            admitted_refs: &inputs.admissions.remote_gc.admitted_refs,
            diagnostics: notes_with_missing(
                &inputs.admissions.remote_gc.diagnostics,
                is_destructive && has_remotes && evidence.remote_gc_refs.is_empty(),
                "remote-gc-evidence-missing",
            )?,
        })?,
    )?;
    let has_missing_refs = is_destructive && has_remotes && is_clearance_missing;
    let has_missing_peers = is_destructive && has_peers && is_clearance_missing;
    push_gate(
        gates,
        plan_gate(PlanGateBuildInput {
            name: "remote-clearance",
            is_required: is_destructive && (has_remotes || has_peers),
            required_refs: &evidence.remote_clearance_refs,
            admitted_refs: &inputs.remote_clearance.admitted_refs,
            diagnostics: sorted_notes(
                &inputs.remote_clearance.diagnostics,
                &[(has_missing_refs || has_missing_peers, "remote-clearance-evidence-missing")],
                "retention GC plan remote-clearance diagnostics",
            )?,
        })?,
    )?;
    push_gate(
        gates,
        plan_gate(PlanGateBuildInput {
            name: "evidence-only-boundary",
            is_required: false,
            required_refs: &[],
            admitted_refs: &[],
            diagnostics: Vec::new(),
        })?,
    )
}

fn requester_gate(requester_ref: Option<&str>) -> crate::failure::Result<PlanGate> {
    let required_refs = requester_ref.map(|reference| vec![reference.to_string()]).unwrap_or_default();
    let diagnostics = match requester_ref {
        Some(_) => Vec::new(),
        None => vec!["retention-requester-missing".to_string()],
    };
    plan_gate(PlanGateBuildInput {
        name: "requester",
        is_required: true,
        required_refs: &required_refs,
        admitted_refs: &required_refs,
        diagnostics,
    })
}

/// The retention evaluation the plan's object would receive now, without writing its receipt.
fn local_gate(
    inputs: &crate::sweep::barrier::muster::GateInputs<'_>,
    index: &crate::holds::reach::ReferenceIndex,
) -> crate::failure::Result<PlanGate> {
    let input = inputs.input;
    let evidence = input.evidence;
    let requester_ref = evidence
        .requester_ref
        .clone()
        .unwrap_or_else(|| synthetic_ref("retention-gc-plan-missing-requester"));
    let local_input = crate::holds::judge::EvaluationInput {
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        requester_ref: &requester_ref,
        is_reference_index_complete: evidence.is_reference_index_complete,
        retained_refs: &evidence.retained_refs,
        remote_refs: &evidence.remote_refs,
        policy_refs: &evidence.policy_refs,
        evidence_refs: &evidence.evidence_refs,
        has_delete_authority: inputs.has_delete_authority,
        has_remote_gc_clearance: inputs.has_remote_gc_clearance,
    };
    let diagnostics = crate::holds::judge::evaluation_diagnostics(&local_input, index)?;
    let required_refs = vec![index.index_ref.clone()];
    let admitted_refs = if diagnostics.is_empty() {
        required_refs.clone()
    } else {
        Vec::new()
    };
    plan_gate(PlanGateBuildInput {
        name: "local-retention",
        is_required: true,
        required_refs: &required_refs,
        admitted_refs: &admitted_refs,
        diagnostics,
    })
}
