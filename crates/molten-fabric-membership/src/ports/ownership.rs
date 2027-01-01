use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosterProviderSnapshot {
    pub profile: MembershipSourceProfile,
    pub view: MembershipView,
    pub descriptors: Vec<NodeDescriptor>,
    pub detector_profiles: Vec<FailureDetectorProfile>,
    pub failure_observations: Vec<FailureObservation>,
    pub reservations: Vec<CapacityReservation>,
    pub observed_now_ticks: u64,
    pub required_compatibility_ref: String,
}

pub trait MembershipPlacementProvider {
    fn provider_kind(&self) -> MembershipProviderKind;
    fn snapshot(&mut self) -> molten_transport_fabric::fabric::BoundaryResult<RosterProviderSnapshot>;
}

/// Canonical current assignment observed from the assignment persistence owner.
/// This is an observation, not permission: callers must independently admit exact operator scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentAssignment {
    pub assignment_ref: String,
    pub assignment: RoleAssignment,
}

/// An intent recorded by `record_intent` that has not been committed, aborted, or reconciled.
/// It is an observation for recovery, not permission to replay its role effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAssignmentIntent {
    /// Canonical identity of the last committed assignment the intent was recorded against.
    pub committed_ref: String,
    pub committed: RoleAssignment,
    pub transition: AssignmentTransition,
    pub intent_ref: String,
}

/// The complete assignment persistence owner: the committed assignment log plus the recovery
/// routes for pending intents and quarantined role slots.
pub trait AssignmentPersistence: AssignmentLog + PendingIntentRecovery + QuarantineRecovery {}

impl<T: AssignmentLog + PendingIntentRecovery + QuarantineRecovery + ?Sized> AssignmentPersistence for T {}

/// Committed role ownership and its strict intent/commit protocol.
pub trait AssignmentLog {
    /// Insert pure Proposed state without replacing an ID. A role successor must bind its exact
    /// released predecessor and advance the durable role-slot epoch and fencing token.
    fn initialize(
        &mut self,
        proposal: &AssignmentProposal,
    ) -> molten_transport_fabric::fabric::BoundaryResult<CurrentAssignment>;

    /// Read committed current role ownership. An unresolved intent or superseded ID fails closed,
    /// never returning an old apparently-current assignment. Pending role effects must not replay.
    fn current(
        &self,
        assignment_id: &str,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Option<CurrentAssignment>>;

    fn record_intent(
        &mut self,
        current: &RoleAssignment,
        transition: &AssignmentTransition,
    ) -> molten_transport_fabric::fabric::BoundaryResult<String>;

    fn commit(
        &mut self,
        transition: &AssignmentTransition,
        intent_ref: &str,
        role_effect_ref: Option<&str>,
    ) -> molten_transport_fabric::fabric::BoundaryResult<String>;
}

/// The role lifecycle port's evidence about one exact recorded intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleIntentEvidence {
    pub assignment_id: String,
    /// The command transition ref of the intent's transition.
    pub transition_ref: String,
    pub kind: AssignmentCommandKind,
    pub intent_ref: String,
    /// The port's evidence identity: a refusal record, or the executed effect's ref.
    pub evidence_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleEffectObservation {
    /// The port definitely never executed the intent's role effect.
    NotExecuted(RoleIntentEvidence),
    /// The port executed the intent's role effect; `evidence_ref` is the effect ref.
    Executed(RoleIntentEvidence),
    /// The port cannot establish the outcome.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleEffectFailure {
    pub message: String,
    pub effect_may_have_happened: bool,
}

pub trait ExtensionRoleLifecyclePort {
    fn activate(&mut self, assignment: &RoleAssignment) -> std::result::Result<String, RoleEffectFailure>;
    fn begin_drain(&mut self, assignment: &RoleAssignment) -> std::result::Result<String, RoleEffectFailure>;
    fn begin_replacement(&mut self, assignment: &RoleAssignment) -> std::result::Result<String, RoleEffectFailure>;
    fn release(&mut self, assignment: &RoleAssignment) -> std::result::Result<String, RoleEffectFailure>;
    fn fail(&mut self, assignment: &RoleAssignment) -> std::result::Result<String, RoleEffectFailure>;
    fn quarantine(&mut self, assignment: &RoleAssignment) -> std::result::Result<String, RoleEffectFailure>;

    /// Observe the outcome of the role effect for one exact recorded intent of `transition`.
    /// Ports that keep no intent-bound effect record report `Unknown`, so recovery stays
    /// uncertain rather than trusting a caller's claim.
    fn observe_intent(&mut self, transition: &AssignmentTransition, intent_ref: &str) -> RoleEffectObservation;
}
