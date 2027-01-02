//! Name-move planning: alias the candidate, rerun transcripts, move the name, cut over.

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Admits the move request before its impact set is computed.
pub fn validate_name_move<G>(input: &NameMovePlanInput<G>) -> Result<()> {
    codec::require_non_empty(&input.name, codec::FieldLabel("upgrade name"))?;
    codec::validate_ref(&input.from_ref, molten_preserves_core::view::FieldLabel("name move from ref"))?;
    codec::validate_ref(&input.to_ref, molten_preserves_core::view::FieldLabel("name move to ref"))?;
    codec::REFS.validate_refs(&input.capability_refs, "upgrade capability ref")?;
    codec::REFS.validate_refs(&input.policy_refs, "upgrade policy ref")?;
    codec::REFS.validate_refs(&input.evidence_refs, "upgrade evidence ref")?;
    codec::validate_ref(&input.initiator_ref, molten_preserves_core::view::FieldLabel("upgrade initiator ref"))
}

/// The plan input of a name move whose dependency impact set is `impact_refs`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn name_move_plan_input<G: Clone>(input: &NameMovePlanInput<G>, impact_refs: Vec<String>) -> UpgradePlanInput<G> {
    UpgradePlanInput {
        session_id: input.session_id.clone(),
        reason: "name-move".to_string(),
        summary: format!("Move {} from {} to {}", input.name, input.from_ref, input.to_ref),
        initiator_ref: input.initiator_ref.clone(),
        capability_refs: input.capability_refs.clone(),
        affected_refs: vec![input.from_ref.clone(), input.to_ref.clone()],
        impact_refs,
        tasks: planned_tasks(input),
        compatibility: UpgradeCompatibilityWindow {
            old_refs: vec![input.from_ref.clone()],
            new_refs: vec![input.to_ref.clone()],
            expires_at: None,
            policy_refs: input.policy_refs.clone(),
        },
        rollback_refs: vec![input.from_ref.clone()],
        policy_refs: input.policy_refs.clone(),
        evidence_refs: input.evidence_refs.clone(),
        source_gate_receipt_values: input.source_gate_receipt_values.clone(),
    }
}

fn planned_tasks<G>(input: &NameMovePlanInput<G>) -> Vec<UpgradeTaskInput> {
    let candidate = format!("{}@candidate", input.name);
    vec![
        planned_task(input, ("compatibility-alias", "compatibility-alias"), candidate, Vec::new()),
        planned_task(input, ("transcript-gate", "transcript-rerun"), input.name.clone(), input.evidence_refs.clone()),
        planned_task(input, ("move-name", "move-name"), input.name.clone(), Vec::new()),
        planned_task(input, ("cutover", "cutover"), input.name.clone(), Vec::new()),
    ]
}

/// A reversible task of the move from `input.from_ref` to `input.to_ref`, named `(task id, kind)`.
fn planned_task<G>(
    input: &NameMovePlanInput<G>,
    identity: (&str, &str),
    subject: String,
    postcondition_refs: Vec<String>,
) -> UpgradeTaskInput {
    UpgradeTaskInput {
        task_id: identity.0.to_string(),
        kind: identity.1.to_string(),
        subject,
        from_ref: Some(input.from_ref.clone()),
        to_ref: Some(input.to_ref.clone()),
        precondition_refs: input.evidence_refs.clone(),
        postcondition_refs,
        reversible: true,
    }
}
