use super::*;

// r[impl molten.audit_f04.replay_preservation]
pub(super) fn index_replays<'a>(
    plan: &Plan,
    history: &'a [PriorOperation],
) -> crate::failures::Result<std::collections::BTreeMap<&'a str, &'a PriorOperation>> {
    let mut indexed = std::collections::BTreeMap::new();
    for operation in history {
        if indexed.insert(operation.operation_id.as_str(), operation).is_some() {
            return Err(crate::failures::Failure::invalid_harness(
                "replication replay has duplicate operation identity",
            ));
        }
    }
    for action in &plan.actions {
        if !is_data_action(action) {
            continue;
        }
        let Some(operation) = indexed.get(action.operation_id.as_str()) else {
            continue;
        };
        let is_committed_match =
            operation_matches_plan_action(plan, action, operation) && operation.outcome != OperationOutcome::Planned;
        let has_valid_result = operation.result_ref.as_deref().is_none_or(valid_ref)
            && (operation.outcome != OperationOutcome::Verified || operation.result_ref.is_some());
        if !is_committed_match || !has_valid_result {
            return Err(crate::failures::Failure::invalid_harness("replication saved operation binding conflicts"));
        }
    }
    debug_assert_eq!(indexed.len(), history.len());
    debug_assert!(indexed.values().all(|op| !op.operation_id.is_empty()));
    Ok(indexed)
}

pub(super) fn is_data_action(action: &Action) -> bool {
    matches!(action.kind, ActionKind::Transfer | ActionKind::Repair | ActionKind::Handoff)
}
