use transactional_reconciliation_core::Blake3IdentityDeriver;

use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const TRANSACTION_SYNTHETIC_CONTEXT: &str = "onixresearch.molten.world-promotion.synthetic-operation.v1";
const HEX_PAIR_BYTES: usize = 2;
const IDENTITY_BYTES: usize = 32;

struct Deriver;

impl Blake3IdentityDeriver for Deriver {
    fn derive_identity(
        &self,
        framed_bytes: &[u8],
    ) -> Result<transactional_reconciliation_core::Identity, transactional_reconciliation_core::CoreError> {
        transactional_reconciliation_core::Identity::new(*blake3::hash(framed_bytes).as_bytes())
    }
}

pub(super) fn transactional_plan(
    request: &RolloutRequest,
    plan_ref: &WorldPromotionPlanRef,
    reservations: &[RolloutReleaseReservation],
    generation: u64,
) -> Result<TransactionalRolloutBlueprint, Vec<RolloutIssue>> {
    let deriver = Deriver;
    let desired = identity(plan_ref.as_str())?;
    let policy = identity(request.policy_ref.as_str())?;
    let predecessor = identity(request.expected_head.as_str())?;
    let authority = identity(request.authority.authority_ref.as_str())?;
    let prerequisites = vec![
        transactional_reconciliation_core::Prerequisite::new(predecessor, predecessor),
        transactional_reconciliation_core::Prerequisite::new(policy, authority),
    ];
    let drafts = tx_drafts(request, reservations, generation)?;
    let operation_limit =
        transactional_reconciliation_core::Bound::new(MAX_WORLD_PROMOTION_TRANSACTION_OPERATIONS).map_err(tx_error)?;
    let prerequisite_limit =
        transactional_reconciliation_core::Bound::new(MAX_WORLD_PROMOTION_PREREQUISITES).map_err(tx_error)?;
    let shared_plan = transactional_reconciliation_core::build_plan(
        &deriver,
        transactional_reconciliation_core::Limits::new(operation_limit, prerequisite_limit),
        transactional_reconciliation_core::PlanningInput::new(
            transactional_reconciliation_core::Revision::observed(request.expected_generation),
            desired,
            policy,
            prerequisites.clone(),
            drafts,
        ),
    )
    .map_err(tx_error)?;
    let current = transactional_reconciliation_core::CurrentFacts::new(
        transactional_reconciliation_core::Revision::observed(request.expected_generation),
        desired,
        policy,
        prerequisites,
    );
    let publication =
        transactional_reconciliation_core::plan_publication(&shared_plan, &current, desired).map_err(tx_error)?;
    let release_operations = transactional_release_operations(&shared_plan, reservations)?;
    let publication_operation = shared_plan
        .operations()
        .first()
        .ok_or_else(|| vec![RolloutIssue::TransactionalMapping("shared-plan-empty".to_string())])?;
    let publication_attempt_identity = identity(&super::derived_reference(super::TRANSACTION_ATTEMPT_CONTEXT, &[
        plan_ref.as_str(),
        request.operation_ref.as_str(),
    ])?)?;
    let publication_reservation = transactional_reconciliation_core::reserve_attempt(
        &shared_plan,
        publication_operation.idempotency_identity(),
        publication_attempt_identity,
    )
    .map_err(tx_error)?;
    let persistence_binding =
        transactional_reconciliation_core::PersistenceBinding::new(publication, publication_reservation, predecessor)
            .map_err(tx_error)?;
    debug_assert_eq!(release_operations.len(), reservations.len());
    debug_assert!(!shared_plan.operations().is_empty());
    Ok(TransactionalRolloutBlueprint {
        shared_plan,
        publication,
        publication_reservation,
        persistence_binding,
        release_operations,
    })
}

pub(in crate::world_promotion) fn tx_current_facts(
    plan: &RolloutBlueprint,
) -> Result<transactional_reconciliation_core::CurrentFacts, Vec<RolloutIssue>> {
    let desired = identity(plan.plan_ref.as_str())?;
    let policy = identity(plan.after.policy_ref.as_str())?;
    let predecessor = identity(plan.before.head.as_str())?;
    let authority = identity(plan.authority_ref.as_str())?;
    Ok(transactional_reconciliation_core::CurrentFacts::new(
        transactional_reconciliation_core::Revision::observed(plan.before.generation),
        desired,
        policy,
        vec![
            transactional_reconciliation_core::Prerequisite::new(predecessor, predecessor),
            transactional_reconciliation_core::Prerequisite::new(policy, authority),
        ],
    ))
}

pub(in crate::world_promotion) fn identity(
    reference: &str,
) -> Result<transactional_reconciliation_core::Identity, Vec<RolloutIssue>> {
    let hex = reference
        .strip_prefix("blake3:")
        .ok_or_else(|| vec![RolloutIssue::TransactionalMapping("identity-prefix".to_string())])?;
    if hex.len() != IDENTITY_BYTES.saturating_mul(HEX_PAIR_BYTES) {
        return Err(vec![RolloutIssue::TransactionalMapping("identity-length".to_string())]);
    }
    let mut bytes = [0_u8; IDENTITY_BYTES];
    for (index, pair) in hex.as_bytes().chunks_exact(HEX_PAIR_BYTES).enumerate() {
        let high = hex_nibble(pair[0])?;
        let low = hex_nibble(pair[1])?;
        bytes[index] = (high << 4) | low;
    }
    transactional_reconciliation_core::Identity::new(bytes).map_err(tx_error)
}

fn tx_drafts(
    request: &RolloutRequest,
    reservations: &[RolloutReleaseReservation],
    generation: u64,
) -> Result<Vec<transactional_reconciliation_core::OperationDraft>, Vec<RolloutIssue>> {
    if reservations.is_empty() {
        return Ok(vec![transactional_reconciliation_core::OperationDraft::new(
            identity(request.candidate_head.as_str())?,
            identity(request.operation_ref.as_str())?,
            transactional_reconciliation_core::Generation::observed(generation),
            identity(&super::derived_reference(TRANSACTION_SYNTHETIC_CONTEXT, &[request.policy_ref.as_str()])?)?,
        )]);
    }
    let drafts: Vec<_> = reservations
        .iter()
        .map(|reservation| {
            Ok(transactional_reconciliation_core::OperationDraft::new(
                identity(reservation.semantic_ref.as_str())?,
                identity(reservation.intent_ref.as_str())?,
                transactional_reconciliation_core::Generation::observed(generation),
                identity(reservation.handler_ref.as_str())?,
            ))
        })
        .collect::<Result<Vec<_>, Vec<RolloutIssue>>>()?;
    debug_assert_eq!(drafts.len(), reservations.len());
    debug_assert!(!drafts.is_empty());
    Ok(drafts)
}

fn transactional_release_operations(
    plan: &transactional_reconciliation_core::ImmutablePlan,
    reservations: &[RolloutReleaseReservation],
) -> Result<Vec<TransactionalReleaseOperation>, Vec<RolloutIssue>> {
    reservations.iter().map(|reservation| build_release_operation(plan, reservation)).collect()
}

fn build_release_operation(
    plan: &transactional_reconciliation_core::ImmutablePlan,
    reservation: &RolloutReleaseReservation,
) -> Result<TransactionalReleaseOperation, Vec<RolloutIssue>> {
    let semantic = identity(reservation.semantic_ref.as_str())?;
    let intent = identity(reservation.intent_ref.as_str())?;
    let shared = plan
        .operations()
        .iter()
        .find(|operation| operation.subject() == semantic && operation.input() == intent)
        .ok_or_else(|| {
            vec![RolloutIssue::TransactionalMapping(
                "release-operation-missing".to_string(),
            )]
        })?;
    let attempt_identity = identity(&super::derived_reference(super::TRANSACTION_ATTEMPT_CONTEXT, &[
        reservation.reservation_ref.as_str(),
        reservation.operation_ref.as_str(),
    ])?)?;
    let initial_attempt =
        transactional_reconciliation_core::reserve_attempt(plan, shared.idempotency_identity(), attempt_identity)
            .map_err(tx_error)?;
    debug_assert_eq!(shared.subject(), semantic);
    debug_assert_eq!(shared.input(), intent);
    Ok(TransactionalReleaseOperation {
        reservation_ref: reservation.reservation_ref.clone(),
        shared_operation_identity: shared.idempotency_identity(),
        initial_attempt,
    })
}

fn hex_nibble(byte: u8) -> Result<u8, Vec<RolloutIssue>> {
    match byte {
        b'0'..=b'9' => Ok(byte.saturating_sub(b'0')),
        b'a'..=b'f' => Ok(byte.saturating_sub(b'a').saturating_add(10)),
        _ => Err(vec![RolloutIssue::TransactionalMapping("identity-hex".to_string())]),
    }
}

fn tx_error(error: transactional_reconciliation_core::CoreError) -> Vec<RolloutIssue> {
    vec![RolloutIssue::TransactionalMapping(format!("{error:?}"))]
}
