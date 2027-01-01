use molten_core::world_operator::*;

/// One narrow adapter for one component-owned world operation kind.
///
/// Implementations must delegate semantic decisions to the existing component
/// service. The workflow owns only ordering and receipt linkage.
pub trait WorldOperationHandler {
    fn kind(&self) -> OpsOperationKind;

    fn owner(&self) -> OpsComponentOwner;

    fn preview(
        &mut self,
        plan: &OpsWorkflowBlueprint,
        operation: &OpsOperationBlueprintNode,
    ) -> molten_node_host::error::Result<OpsVoucherLink>;

    fn execute(
        &mut self,
        plan: &OpsWorkflowBlueprint,
        operation: &OpsOperationBlueprintNode,
        admission: Option<&OpsOperationApplyAdmission>,
    ) -> molten_node_host::error::Result<OpsVoucherLink>;
}

/// Supplies a fresh mutable observation immediately before one mutation.
pub trait WorldOperationCurrentFactsPort {
    fn observe_current(
        &mut self,
        plan: &OpsWorkflowBlueprint,
        operation: &OpsOperationBlueprintNode,
    ) -> molten_node_host::error::Result<OpsOperationCurrentFacts>;
}

/// Persists a canonical workflow record after the core validates its meaning.
pub trait WorldWorkflowRecordPort {
    fn publish(&mut self, record: &super::CanonicalWorldOperatorRecord) -> molten_node_host::error::Result<String>;
}
