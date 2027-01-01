#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentPolicyObservation {
    pub policy_json: String,
    pub policy_ref: String,
    pub generation: u64,
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinearOwnershipObservation {
    pub capability_ref: String,
    pub generation: u64,
    pub source_active: bool,
    pub destination_active: bool,
    pub observation_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LinearTransferOutcome {
    Committed(Box<molten_core::world_branch_authority::WorldBranchRealizationObservation>),
    Denied,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ActivationOutcome {
    Activated,
    Denied,
    Unknown,
}

impl ActivationOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Activated => "activated",
            Self::Denied => "denied",
            Self::Unknown => "unknown",
        }
    }
}

pub trait CurrentBranchPolicyPort {
    fn observe_policy(&mut self) -> molten_node_host::error::Result<CurrentPolicyObservation>;
}

pub trait CurrentBranchAuthorityPort {
    fn observe_authority(
        &mut self,
        facts: &molten_core::world_branch_authority::WorldBranchAuthorityFacts,
    ) -> molten_node_host::error::Result<molten_core::world_branch_authority::CurrentAuthorityFacts>;
}

pub trait DestinationGrantPort {
    fn realize_destination_grant(
        &mut self,
        plan: &molten_core::world_branch_authority::WorldBranchAuthorityPlan,
    ) -> molten_node_host::error::Result<molten_core::world_branch_authority::WorldBranchRealizationObservation>;
}

pub trait LinearAuthorityTransferPort {
    fn observe_ownership(
        &mut self,
        plan: &molten_core::world_branch_authority::WorldBranchAuthorityPlan,
    ) -> molten_node_host::error::Result<LinearOwnershipObservation>;

    fn transfer(
        &mut self,
        plan: &molten_core::world_branch_authority::WorldBranchAuthorityPlan,
        expected_generation: u64,
        operation_ref: &str,
    ) -> molten_node_host::error::Result<LinearTransferOutcome>;

    fn reconcile_transfer(
        &mut self,
        plan: &molten_core::world_branch_authority::WorldBranchAuthorityPlan,
        operation_ref: &str,
    ) -> molten_node_host::error::Result<Option<molten_core::world_branch_authority::WorldBranchRealizationObservation>>;
}

pub trait SimulationAuthorityPort {
    fn bind_simulation(
        &mut self,
        plan: &molten_core::world_branch_authority::WorldBranchAuthorityPlan,
    ) -> molten_node_host::error::Result<molten_core::world_branch_authority::WorldBranchRealizationObservation>;
}

pub trait PromotionReservationPort {
    fn admit_promotion_reservation(
        &mut self,
        plan: &molten_core::world_branch_authority::WorldBranchAuthorityPlan,
    ) -> molten_node_host::error::Result<molten_core::world_branch_authority::WorldBranchPromotionReservationAdmission>;
}

pub trait BranchActivationPort {
    fn activate(
        &mut self,
        decision: &molten_core::world_branch_authority::WorldBranchActivationDecision,
    ) -> molten_node_host::error::Result<ActivationOutcome>;

    fn reconcile_activation(
        &mut self,
        decision: &molten_core::world_branch_authority::WorldBranchActivationDecision,
    ) -> molten_node_host::error::Result<ActivationOutcome>;
}

pub trait BranchAuthorityReceiptPort {
    fn publish_receipt(&mut self, receipt_ref: &str, canonical_json: &[u8]) -> molten_node_host::error::Result<()>;
}

pub trait WorldBranchAuthorityRuntime:
    CurrentBranchPolicyPort
    + CurrentBranchAuthorityPort
    + DestinationGrantPort
    + LinearAuthorityTransferPort
    + SimulationAuthorityPort
    + PromotionReservationPort
    + BranchActivationPort
    + BranchAuthorityReceiptPort
{
}

impl<T> WorldBranchAuthorityRuntime for T where T: CurrentBranchPolicyPort
        + CurrentBranchAuthorityPort
        + DestinationGrantPort
        + LinearAuthorityTransferPort
        + SimulationAuthorityPort
        + PromotionReservationPort
        + BranchActivationPort
        + BranchAuthorityReceiptPort
{
}
