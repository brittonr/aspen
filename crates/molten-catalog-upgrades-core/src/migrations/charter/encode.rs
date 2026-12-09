//! The canonical `<upgrade-plan-v1 ...>` value.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The checks every plan carries.
pub(crate) const PLAN_CHECKS: &[&str] = &[
    "canonical-plan-hash",
    "task-status-receipt-backed",
    "names-are-metadata",
    "compatibility-window-explicit",
    "policy-admission-required",
    "strict-octet-source-gate-bound",
    "structured-session-surfaces",
    "external-workflows-not-replaced",
    "no-ucm-clone",
];

/// Admits `input`, validates every strict Octet source-gate receipt through `gates`, and builds the
/// plan; its evidence refs are the input's plus each source-gate validation ref, sorted and
/// distinct.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn upgrade_plan_value<G, P>(input: &UpgradePlanInput<G>, gates: &mut P) -> Result<PackedValue, P::Error>
where P: SourceGatePort<G> {
    super::admission::validate_plan_input(input)?;
    let validation_refs = super::octet::validate_upgrade_source_gates(input, gates)?;
    let evidence_refs = codec::sorted_refs(input.evidence_refs.iter().cloned().chain(validation_refs).collect());
    Ok(plan_record(input, &evidence_refs)?)
}

fn plan_record<G>(input: &UpgradePlanInput<G>, evidence_refs: &[String]) -> Result<PackedValue> {
    let tasks = input.tasks.iter().map(upgrade_task_value).collect::<Result<Vec<_>>>()?;
    Ok(record("upgrade-plan-v1", vec![
        string(UPGRADE_PLAN_SCHEMA),
        record("session", vec![string(&input.session_id)]),
        record("summary", vec![string(&input.reason), string(&input.summary)]),
        record("initiator", vec![string(&input.initiator_ref), refs_sequence(&input.capability_refs)]),
        record("affected", vec![refs_sequence(&input.affected_refs)]),
        record("impact", vec![refs_sequence(&input.impact_refs)]),
        record("tasks", vec![sequence(tasks)]),
        compatibility_window_value(&input.compatibility)?,
        record("rollback-rules", vec![refs_sequence(&input.rollback_refs)]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        record("evidence", vec![refs_sequence(evidence_refs)]),
        codec::passing_checks(PLAN_CHECKS),
    ]))
}
