use super::*;

/// Resolution of a pending intent whose role effect may already have happened. Each route
/// carries the port whose observation or authorization the owner verifies; the caller supplies
/// no evidence refs.
#[octet::sealed_enum]
pub enum PendingIntentReconciliation<'a> {
    /// Commit the exact pending transition only if the role lifecycle port observes, for this
    /// exact intent, that its effect completed; the observed effect ref becomes the commit's
    /// effect evidence. Any other observation leaves the intent pending and uncertain.
    ConfirmObservedEffect {
        lifecycle: &'a mut dyn ExtensionRoleLifecyclePort,
    },
    /// The effect outcome cannot be established: quarantine the last committed assignment under a
    /// transition ref derived from the intent, mark the old owner uncertain, and persist the
    /// quarantine reconciliation record citing the authorization the quarantine authority issued
    /// for this exact assignment and intent. The pending role effect is never replayed; the slot
    /// moves on only through a fenced quarantine successor.
    QuarantineUncertain {
        authority: &'a mut dyn QuarantineAuthorityPort,
    },
}

/// The exact recovery a quarantine authority is asked to authorize.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantineAuthorizationRequest {
    pub assignment_id: String,
    /// Canonical ref of the assignment as last committed by the owner.
    pub committed_assignment_ref: String,
    pub basis: QuarantineReconciliationBasis,
}

/// An authority's decision for one exact `QuarantineAuthorizationRequest`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantineAuthorization {
    pub request: QuarantineAuthorizationRequest,
    pub authorization_ref: String,
}

/// Operator or policy authority that decides whether an uncertain role slot may be resolved by
/// quarantine. A denial is an error; an authorization must echo the exact request.
pub trait QuarantineAuthorityPort {
    fn authorize_quarantine(
        &mut self,
        request: &QuarantineAuthorizationRequest,
    ) -> molten_transport_fabric::fabric::BoundaryResult<QuarantineAuthorization>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciledAssignment {
    pub reconcile_ref: String,
    pub current: CurrentAssignment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingIntentTarget<'a> {
    pub assignment_id: &'a str,
    pub intent_ref: &'a str,
}

/// Recovery of an intent recorded but not committed, without replaying its role effect.
pub trait PendingIntentRecovery {
    /// Read the unresolved intent for an assignment, if any. Never replays its role effect.
    // r[impl molten.fabric_membership.recoverable_pending_and_quarantined_slots]
    fn inspect_pending(
        &self,
        assignment_id: &str,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Option<PendingAssignmentIntent>>;

    /// Clear the exact pending intent and keep the last committed assignment. An effectless
    /// transition (`reserve`, `assign`, `acknowledge`, per the persisted intent) aborts directly.
    /// Otherwise the owner asks `lifecycle` about this exact intent and aborts only on a
    /// `RoleEffectObservation::NotExecuted` bound to it; anything else fails closed as uncertain,
    /// leaving `reconcile_pending_intent` as the only route.
    // r[impl molten.fabric_membership.recoverable_pending_and_quarantined_slots]
    fn abort_pre_effect_intent(
        &mut self,
        target: PendingIntentTarget<'_>,
        lifecycle: &mut dyn ExtensionRoleLifecyclePort,
    ) -> molten_transport_fabric::fabric::BoundaryResult<CurrentAssignment>;

    /// Resolve the exact pending intent whose role effect may have happened, preserving
    /// uncertainty unless the lifecycle port observes the exact intent's effect as executed.
    // r[impl molten.fabric_membership.recoverable_pending_and_quarantined_slots]
    fn reconcile_pending_intent(
        &mut self,
        target: PendingIntentTarget<'_>,
        reconciliation: PendingIntentReconciliation<'_>,
    ) -> molten_transport_fabric::fabric::BoundaryResult<ReconciledAssignment>;
}

/// Reconciliation and fenced succession of quarantined role slots.
pub trait QuarantineRecovery {
    /// Read the reconciliation record this owner persisted when the assignment was quarantined.
    // r[impl molten.fabric_membership.recoverable_pending_and_quarantined_slots]
    fn quarantine_reconciliation(
        &self,
        assignment_id: &str,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Option<QuarantineReconciliation>>;

    /// Migrate a `Quarantined` record written before reconciliation records existed: with no
    /// pending intent and no record, ask `authority` to authorize the exact quarantined
    /// assignment and its quarantine transition, then persist a `LegacyRecord` reconciliation.
    // r[impl molten.fabric_membership.recoverable_pending_and_quarantined_slots]
    fn reconcile_legacy_quarantine(
        &mut self,
        assignment_id: &str,
        authority: &mut dyn QuarantineAuthorityPort,
    ) -> molten_transport_fabric::fabric::BoundaryResult<QuarantineReconciliation>;

    /// Insert a fenced successor over a `Quarantined` role-slot owner. Before the role slot
    /// changes owner, the clearance is checked against the persisted reconciliation record for
    /// the exact quarantined predecessor and against a fence observed from `fencing`, which must
    /// already enforce the successor's advanced epoch and token.
    // r[impl molten.fabric_membership.recoverable_pending_and_quarantined_slots]
    fn initialize_quarantine_successor(
        &mut self,
        proposal: &AssignmentProposal,
        clearance: &QuarantineClearance,
        fencing: &mut dyn FencingAuthorityPort,
    ) -> molten_transport_fabric::fabric::BoundaryResult<CurrentAssignment>;
}

/// Independent observation of the fence a fencing authority currently enforces.
pub trait FencingAuthorityPort {
    /// Observe the fence enforced for `successor`'s role slot and fencing profile.
    fn observe_fence(
        &mut self,
        successor: &RoleAssignment,
    ) -> molten_transport_fabric::fabric::BoundaryResult<FenceObservation>;
}
