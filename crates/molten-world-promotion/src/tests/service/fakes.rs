use super::*;

pub(super) struct FailingStore {
    pub(super) inner: LocalWorldPromotionStore,
}
impl WorldPromotionCommitPort for FailingStore {
    fn commit_promotion(
        &mut self,
        plan: &WorldPromotionPlan,
        canonical_plan: &CanonicalWorldPromotionRecord,
        reservations: &[CanonicalWorldPromotionRecord],
        facts: &WorldPromotionTransactionFacts,
    ) -> molten_node_host::error::Result<WorldPromotionCommitObservation> {
        self.inner.commit_promotion(plan, canonical_plan, reservations, facts)
    }
    fn read_back_promotion(
        &self,
        plan: &WorldPromotionPlan,
    ) -> molten_node_host::error::Result<WorldPromotionReadBackObservation> {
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
    ) -> molten_node_host::error::Result<Option<WorldReleaseReservation>> {
        self.inner.read_reservation(reservation_ref)
    }
    fn list_reservations(&self) -> molten_node_host::error::Result<Vec<WorldReleaseReservation>> {
        self.inner.list_reservations()
    }
    fn claim_reservation(
        &mut self,
        reservation_ref: &WorldReleaseReservationRef,
    ) -> molten_node_host::error::Result<Option<WorldReleaseReservation>> {
        self.inner.claim_reservation(reservation_ref)
    }
    fn update_reservation(&mut self, reservation: &WorldReleaseReservation) -> molten_node_host::error::Result<()> {
        self.inner.update_reservation(reservation)
    }
    fn store_attempt(&mut self, attempt: &WorldAttemptRecord) -> molten_node_host::error::Result<()> {
        self.inner.store_attempt(attempt)
    }
    fn read_attempt(
        &self,
        attempt_ref: &WorldReleaseAttemptRef,
    ) -> molten_node_host::error::Result<Option<WorldAttemptRecord>> {
        self.inner.read_attempt(attempt_ref)
    }
    fn list_attempts(&self) -> molten_node_host::error::Result<Vec<WorldAttemptRecord>> {
        self.inner.list_attempts()
    }
}
impl WorldPromotionTransitionPort for FailingStore {
    fn record_attempt_transition(
        &mut self,
        reservation: &WorldReleaseReservation,
        attempt: &WorldAttemptRecord,
    ) -> molten_node_host::error::Result<()> {
        // Admit the pre-dispatch `attempting` write; fail only the post-error uncertain record.
        if attempt.state == WorldReleaseState::Uncertain {
            return Err(molten_node_host::error::Failure::invalid_harness("store boom"));
        }
        self.inner.record_attempt_transition(reservation, attempt)
    }
    fn observe_live(
        &self,
        branch_id: &molten_core::world_head::WorldBranchId,
        nonce: &WorldPromotionGrantNonce,
    ) -> molten_node_host::error::Result<WorldPromotionLiveFacts> {
        self.inner.observe_live(branch_id, nonce)
    }
    fn apply_operator_mutation(&mut self, mutation: &WorldOperatorMutation) -> molten_node_host::error::Result<()> {
        self.inner.apply_operator_mutation(mutation)
    }
}

pub(super) struct FailingDispatcher;
impl WorldEffectDispatcherPort for FailingDispatcher {
    fn dispatch(&mut self, _plan: &WorldDispatchPlan) -> molten_node_host::error::Result<WorldAttemptObservation> {
        Err(molten_node_host::error::Failure::invalid_harness("dispatcher boom"))
    }
}
