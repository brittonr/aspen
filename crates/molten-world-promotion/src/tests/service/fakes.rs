use super::*;

pub(super) struct FailingStore {
    pub(super) inner: LocalWorldPromotionStore,
}
impl WorldPromotionCommitPort for FailingStore {
    fn commit_promotion(
        &mut self,
        plan: &RolloutBlueprint,
        canonical_plan: &CanonicalWorldPromotionRecord,
        reservations: &[CanonicalWorldPromotionRecord],
        facts: &RolloutTransactionFacts,
    ) -> molten_node_host::error::Result<RolloutCommitObservation> {
        self.inner.commit_promotion(plan, canonical_plan, reservations, facts)
    }
    fn read_back_promotion(
        &self,
        plan: &RolloutBlueprint,
    ) -> molten_node_host::error::Result<RolloutReadBackObservation> {
        self.inner.read_back_promotion(plan)
    }
    fn read_promotion_identity(
        &self,
        operation_ref: &WorldPromotionOperationRef,
    ) -> molten_node_host::error::Result<Option<StoredPromotionIdentity>> {
        self.inner.read_promotion_identity(operation_ref)
    }
}
impl WorldPromotionBookkeepingPort for FailingStore {
    fn read_reservation(
        &self,
        reservation_ref: &WorldReleaseReservationRef,
    ) -> molten_node_host::error::Result<Option<RolloutReleaseReservation>> {
        self.inner.read_reservation(reservation_ref)
    }
    fn list_reservations(&self) -> molten_node_host::error::Result<Vec<RolloutReleaseReservation>> {
        self.inner.list_reservations()
    }
    fn claim_reservation(
        &mut self,
        reservation_ref: &WorldReleaseReservationRef,
    ) -> molten_node_host::error::Result<Option<RolloutReleaseReservation>> {
        self.inner.claim_reservation(reservation_ref)
    }
    fn update_reservation(&mut self, reservation: &RolloutReleaseReservation) -> molten_node_host::error::Result<()> {
        self.inner.update_reservation(reservation)
    }
    fn store_attempt(&mut self, attempt: &RolloutAttemptRecord) -> molten_node_host::error::Result<()> {
        self.inner.store_attempt(attempt)
    }
    fn read_attempt(
        &self,
        attempt_ref: &WorldReleaseAttemptRef,
    ) -> molten_node_host::error::Result<Option<RolloutAttemptRecord>> {
        self.inner.read_attempt(attempt_ref)
    }
    fn list_attempts(&self) -> molten_node_host::error::Result<Vec<RolloutAttemptRecord>> {
        self.inner.list_attempts()
    }
}
impl WorldPromotionTransitionPort for FailingStore {
    fn record_attempt_transition(
        &mut self,
        reservation: &RolloutReleaseReservation,
        attempt: &RolloutAttemptRecord,
    ) -> molten_node_host::error::Result<()> {
        // Admit the pre-dispatch `attempting` write; fail only the post-error uncertain record.
        if attempt.state == RolloutReleaseState::Uncertain {
            return Err(molten_node_host::error::Failure::invalid_harness("store boom"));
        }
        self.inner.record_attempt_transition(reservation, attempt)
    }
    fn observe_live(
        &self,
        branch_id: &molten_core::world_head::TipBranchId,
        nonce: &RolloutPermitNonce,
    ) -> molten_node_host::error::Result<RolloutLiveFacts> {
        self.inner.observe_live(branch_id, nonce)
    }
    fn apply_operator_mutation(&mut self, mutation: &WorldOperatorMutation) -> molten_node_host::error::Result<()> {
        self.inner.apply_operator_mutation(mutation)
    }
}

pub(super) struct FailingDispatcher;
impl WorldEffectDispatcherPort for FailingDispatcher {
    fn dispatch(&mut self, _plan: &RolloutSendPlan) -> molten_node_host::error::Result<RolloutAttemptObservation> {
        Err(molten_node_host::error::Failure::invalid_harness("dispatcher boom"))
    }
}
