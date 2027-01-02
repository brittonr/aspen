//! Receiver-side closure plans: the receiver, not the sender, computes which dependencies it
//! already holds and which it fetches; refs the sender pushed beyond that set are diagnosed and
//! carry no authority.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const PLAN_ARITY: u64 = REMOTE_EXECUTION_CLOSURE_PLAN_FIELDS + 1;

struct RemoteExecutionClosurePlanValueInput<'a> {
    root_artifact_ref: &'a str,
    dependency_refs: &'a [String],
    already_present_refs: &'a [String],
    missing_refs: &'a [String],
    selected_fetch_refs: &'a [String],
    sender_extra_refs: &'a [String],
    diagnostics: &'a [String],
}

// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn plan_remote_execution_closure(input: RemoteExecutionClosurePlanInput) -> Result<RemoteExecutionClosurePlan> {
    let descriptor = parse_remote_execution_closure_descriptor(&input.closure_descriptor)?;
    validate_refs(&input.receiver_present_refs, "remote execution receiver present ref")?;
    validate_refs(&input.sender_payload_refs, "remote execution sender payload ref")?;
    let present = sorted_unique(&input.receiver_present_refs);
    let (already_present_refs, missing_refs) =
        partition_remote_execution_closure_refs(&descriptor.dependency_refs, &present)?;
    let sender_extra_refs = remote_execution_sender_extra_refs(&input.sender_payload_refs, &missing_refs)?;
    let diagnostics = remote_execution_sender_extra_diagnostics(&sender_extra_refs)?;
    let selected_fetch_refs = missing_refs.clone();
    debug_assert_eq!(already_present_refs.len().saturating_add(missing_refs.len()), descriptor.dependency_refs.len());
    debug_assert_eq!(diagnostics.len(), sender_extra_refs.len());
    let value = remote_execution_closure_plan_value(&RemoteExecutionClosurePlanValueInput {
        root_artifact_ref: &descriptor.root_artifact_ref,
        dependency_refs: &descriptor.dependency_refs,
        already_present_refs: &already_present_refs,
        missing_refs: &missing_refs,
        selected_fetch_refs: &selected_fetch_refs,
        sender_extra_refs: &sender_extra_refs,
        diagnostics: &diagnostics,
    })?;
    Ok(RemoteExecutionClosurePlan {
        plan_ref: canonical_hash(&value),
        root_artifact_ref: descriptor.root_artifact_ref,
        dependency_refs: descriptor.dependency_refs,
        already_present_refs,
        selected_fetch_refs,
        missing_refs,
        sender_extra_refs,
        diagnostics,
        value,
    })
}

pub fn parse_remote_execution_closure_plan(value: &PackedValue) -> Result<RemoteExecutionClosurePlan> {
    let fields = simple_record_fields(value, "remote-execution-closure-plan-v1", PLAN_ARITY)?;
    require_schema(
        &fields[0],
        REMOTE_EXECUTION_CLOSURE_PLAN_SCHEMA,
        molten_preserves_core::view::FieldLabel("remote execution closure plan schema"),
    )?;
    let checks = parse_checks(&fields[8])?;
    require_check(
        &checks,
        "receiver-selected-fetch-set",
        molten_preserves_core::view::FieldLabel("remote execution closure plan"),
    )?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(PLAN_ARITY));
    debug_assert!(!checks.is_empty());
    Ok(RemoteExecutionClosurePlan {
        plan_ref: canonical_hash(value),
        root_artifact_ref: record_ref(&fields[1], "root")?,
        dependency_refs: record_ref_sequence(&fields[2], "dependencies")?,
        already_present_refs: record_ref_sequence(&fields[3], "already-present")?,
        missing_refs: record_ref_sequence(&fields[4], "missing")?,
        selected_fetch_refs: record_ref_sequence(&fields[5], "selected-fetch")?,
        sender_extra_refs: record_ref_sequence(&fields[6], "sender-extra")?,
        diagnostics: record_string_sequence(&fields[7], "diagnostics")?,
        value: value.clone(),
    })
}

/// The dependencies the receiver already holds and those it lacks, each in dependency order.
fn partition_remote_execution_closure_refs(
    dependency_refs: &[String],
    present_refs: &[String],
) -> Result<(Vec<String>, Vec<String>)> {
    let mut already_present_refs = Vec::new();
    let mut missing_refs = Vec::new();
    for dependency_ref in dependency_refs {
        if present_refs.contains(dependency_ref) {
            push_bounded(
                &mut already_present_refs,
                dependency_ref.clone(),
                MAX_JOB_REFS,
                "remote execution present refs",
            )?;
        } else {
            push_bounded(&mut missing_refs, dependency_ref.clone(), MAX_JOB_REFS, "remote execution missing refs")?;
        }
    }
    Ok((already_present_refs, missing_refs))
}

/// The sender's payload refs the receiver did not select, in payload order.
fn remote_execution_sender_extra_refs(sender_payload_refs: &[String], missing_refs: &[String]) -> Result<Vec<String>> {
    let mut sender_extra_refs = Vec::new();
    for sender_ref in sender_payload_refs {
        if !missing_refs.contains(sender_ref) {
            push_bounded(
                &mut sender_extra_refs,
                sender_ref.clone(),
                MAX_JOB_REFS,
                "remote execution sender extra refs",
            )?;
        }
    }
    Ok(sender_extra_refs)
}

fn remote_execution_sender_extra_diagnostics(sender_extra_refs: &[String]) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    for reference in sender_extra_refs {
        push_bounded(
            &mut diagnostics,
            format!("sender pushed unrequested remote execution ref {reference}"),
            MAX_REMOTE_EXECUTION_DIAGNOSTICS,
            "remote execution closure diagnostics",
        )?;
    }
    Ok(diagnostics)
}

fn remote_execution_closure_plan_value(input: &RemoteExecutionClosurePlanValueInput<'_>) -> Result<PackedValue> {
    validate_ref(
        input.root_artifact_ref,
        molten_preserves_core::view::FieldLabel("remote execution closure plan root ref"),
    )?;
    validate_refs(input.dependency_refs, "remote execution closure plan dependency ref")?;
    validate_refs(input.already_present_refs, "remote execution closure plan present ref")?;
    validate_refs(input.missing_refs, "remote execution closure plan missing ref")?;
    validate_refs(input.selected_fetch_refs, "remote execution closure plan selected fetch ref")?;
    validate_refs(input.sender_extra_refs, "remote execution closure plan sender extra ref")?;
    debug_assert!(!input.root_artifact_ref.is_empty());
    debug_assert_eq!(input.selected_fetch_refs.len(), input.missing_refs.len());
    Ok(record("remote-execution-closure-plan-v1", vec![
        string(REMOTE_EXECUTION_CLOSURE_PLAN_SCHEMA),
        record("root", vec![string(input.root_artifact_ref)]),
        record("dependencies", vec![sorted_refs_value(input.dependency_refs)]),
        record("already-present", vec![sorted_refs_value(input.already_present_refs)]),
        record("missing", vec![sorted_refs_value(input.missing_refs)]),
        record("selected-fetch", vec![sorted_refs_value(input.selected_fetch_refs)]),
        record("sender-extra", vec![sorted_refs_value(input.sender_extra_refs)]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        passing_checks(&["receiver-selected-fetch-set", "sender-extras-non-authority"]),
    ]))
}
