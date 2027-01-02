/// True when two reservation records differ at most in their mutable state.
pub(in crate::store) fn is_same_reservation_identity(
    left: &molten_core::world_promotion::RolloutReleaseReservation,
    right: &molten_core::world_promotion::RolloutReleaseReservation,
) -> bool {
    left.reservation_ref == right.reservation_ref
        && left.promotion_ref == right.promotion_ref
        && left.operation_ref == right.operation_ref
        && left.candidate_head == right.candidate_head
        && left.intent_ref == right.intent_ref
        && left.semantic_ref == right.semantic_ref
        && left.handler_ref == right.handler_ref
        && left.adapter_ref == right.adapter_ref
        && left.generation == right.generation
}

pub(super) fn allowed_attempt_transition(
    before: molten_core::world_promotion::RolloutReleaseState,
    after: molten_core::world_promotion::RolloutReleaseState,
) -> bool {
    before == after
        || matches!(
            (before, after),
            (
                molten_core::world_promotion::RolloutReleaseState::Attempting,
                molten_core::world_promotion::RolloutReleaseState::Observed
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Attempting,
                molten_core::world_promotion::RolloutReleaseState::Uncertain
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Attempting,
                molten_core::world_promotion::RolloutReleaseState::Conflict
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Observed,
                molten_core::world_promotion::RolloutReleaseState::Acknowledged
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Uncertain,
                molten_core::world_promotion::RolloutReleaseState::Reconciled
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Uncertain,
                molten_core::world_promotion::RolloutReleaseState::Abandoned
            )
        )
}

pub(super) fn allowed_transition(
    before: molten_core::world_promotion::RolloutReleaseState,
    after: molten_core::world_promotion::RolloutReleaseState,
) -> bool {
    before == after
        || matches!(
            (before, after),
            (
                molten_core::world_promotion::RolloutReleaseState::Committed,
                molten_core::world_promotion::RolloutReleaseState::Claimed
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Committed,
                molten_core::world_promotion::RolloutReleaseState::Blocked
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Committed,
                molten_core::world_promotion::RolloutReleaseState::Denied
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Claimed,
                molten_core::world_promotion::RolloutReleaseState::Attempting
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Claimed,
                molten_core::world_promotion::RolloutReleaseState::Blocked
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Attempting,
                molten_core::world_promotion::RolloutReleaseState::Observed
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Attempting,
                molten_core::world_promotion::RolloutReleaseState::Uncertain
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Attempting,
                molten_core::world_promotion::RolloutReleaseState::Conflict
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Observed,
                molten_core::world_promotion::RolloutReleaseState::Acknowledged
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Uncertain,
                molten_core::world_promotion::RolloutReleaseState::Reconciled
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Uncertain,
                molten_core::world_promotion::RolloutReleaseState::Abandoned
            ) | (
                molten_core::world_promotion::RolloutReleaseState::Blocked,
                molten_core::world_promotion::RolloutReleaseState::Denied
            )
        )
}
