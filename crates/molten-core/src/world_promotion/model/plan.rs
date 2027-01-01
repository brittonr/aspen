use super::reference::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum RolloutIntentReleaseClass {
    Release,
    Deny,
    Simulate,
    Retain,
}

impl RolloutIntentReleaseClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Deny => "deny",
            Self::Simulate => "simulate",
            Self::Retain => "retain",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "release" => Some(Self::Release),
            "deny" => Some(Self::Deny),
            "simulate" => Some(Self::Simulate),
            "retain" => Some(Self::Retain),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutEffectIntent {
    pub intent_ref: WorldEffectIntentRef,
    pub semantic_ref: WorldSemanticIntentRef,
    pub handler_ref: WorldPromotionHandlerRef,
    pub adapter_ref: WorldPromotionAdapterRef,
    pub release_class: Option<RolloutIntentReleaseClass>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutAuthorityObservation {
    pub authority_ref: WorldPromotionAuthorityRef,
    pub policy_ref: crate::world_head::WorldHeadPolicyRef,
    pub observed_generation: u64,
    pub admitted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RolloutBounds {
    pub max_intents: usize,
    pub max_reservations: usize,
}

impl RolloutBounds {
    pub const fn standard() -> Self {
        Self {
            max_intents: super::super::MAX_WORLD_PROMOTION_INTENTS,
            max_reservations: super::super::MAX_WORLD_PROMOTION_INTENTS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutRequest {
    pub operation_ref: WorldPromotionOperationRef,
    pub branch_id: crate::world_head::TipBranchId,
    pub branch_class: crate::world_head::TipBranchClass,
    pub expected_head: crate::world_commit::WorldCommitRef,
    pub candidate_head: crate::world_commit::WorldCommitRef,
    pub expected_generation: u64,
    pub policy_ref: crate::world_head::WorldHeadPolicyRef,
    pub authority: RolloutAuthorityObservation,
    pub intent_closure_complete: bool,
    pub simulation_only: bool,
    pub intents: Vec<RolloutEffectIntent>,
    pub bounds: RolloutBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutReleaseReservation {
    pub reservation_ref: WorldReleaseReservationRef,
    pub promotion_ref: WorldPromotionPlanRef,
    pub operation_ref: WorldPromotionOperationRef,
    pub candidate_head: crate::world_commit::WorldCommitRef,
    pub intent_ref: WorldEffectIntentRef,
    pub semantic_ref: WorldSemanticIntentRef,
    pub handler_ref: WorldPromotionHandlerRef,
    pub adapter_ref: WorldPromotionAdapterRef,
    pub generation: u64,
    pub state: super::dispatch::RolloutReleaseState,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransactionalReleaseOperation {
    pub reservation_ref: WorldReleaseReservationRef,
    pub shared_operation_identity: transactional_reconciliation_core::Identity,
    pub initial_attempt: transactional_reconciliation_core::AttemptReservation,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransactionalRolloutBlueprint {
    pub shared_plan: transactional_reconciliation_core::ImmutablePlan,
    pub publication: transactional_reconciliation_core::PublicationIntent,
    pub publication_reservation: transactional_reconciliation_core::AttemptReservation,
    pub persistence_binding: transactional_reconciliation_core::PersistenceBinding,
    pub release_operations: Vec<TransactionalReleaseOperation>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RolloutBlueprint {
    pub plan_ref: WorldPromotionPlanRef,
    pub operation_ref: WorldPromotionOperationRef,
    pub identity: super::identity::RolloutDigest,
    pub authority_ref: WorldPromotionAuthorityRef,
    pub before: crate::world_head::TipState,
    pub after: crate::world_head::TipState,
    pub intents: Vec<RolloutEffectIntent>,
    pub reservations: Vec<RolloutReleaseReservation>,
    pub transaction: TransactionalRolloutBlueprint,
    pub external_effects_completed: bool,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum RolloutIssue {
    InvalidBounds,
    IntentLimitExceeded,
    ReservationLimitExceeded,
    DuplicateIntent(String),
    DuplicateSemanticIntent(String),
    IntentClosureIncomplete,
    IntentMaterialUnavailable,
    IntentUnclassified(String),
    SimulationBranchDenied,
    BranchClassDenied,
    CandidateEqualsActive,
    GenerationOverflow,
    AuthorityDenied,
    AuthorityPolicyMismatch,
    AuthorityGenerationMismatch,
    AuthorityActionMismatch,
    AuthorityTargetMismatch,
    AuthorityExpired,
    AuthorityNonceConsumed,
    AuthorityHeadStale,
    ReservationSetMismatch,
    ReservationNotCommitted,
    DispatchGenerationMismatch,
    DispatchAuthorityDenied,
    DispatchPolicyDenied,
    DispatchCapabilityDenied,
    DispatchHandlerMismatch,
    DispatchAdapterMismatch,
    AttemptIdentityReused,
    RetryAcknowledgementRequired,
    ObservationReservationMismatch,
    ObservationNotAcknowledged,
    ObservationReferenceMissing,
    ObservationSuccessorUnchanged,
    ObservationTraceInvalid,
    TransactionalMapping(String),
    PromotionIdentityConflict,
}
