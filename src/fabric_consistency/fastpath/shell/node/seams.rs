//! The node's ports: the durable acceptance table, the proposal buffer between acceptance and the
//! base `Propose`, and the routing decision.

type Record = molten_fastpath_core::acceleration::accept::AcceptanceRecord;

/// The durable acceptance table as the core sees it.
pub trait AcceptanceDurability {
    /// Commit `record` durably and return its durability ref; only then may it be acknowledged.
    fn persist(&mut self, record: &Record) -> crate::failures::Result<String>;

    /// Clear the previous view's records and record `view` as installed.
    fn install(&mut self, view: u64) -> crate::failures::Result<()>;
}

/// The leader's buffer between acceptance and the base `Propose`. It must declare whether it
/// preserves acceptance order; the core checks every release against that declaration.
pub trait ProposalBuffer {
    fn preserves_order(&self) -> bool;

    fn push(&mut self, proposal: super::QueuedProposal);

    /// Release buffered proposals to the base engine, in the order they leave the buffer.
    fn release(&mut self) -> Vec<super::QueuedProposal>;
}

/// The routing decision port; `HelmRouter` binds it to the routing profile and its telemetry.
pub trait FastPathRouter {
    fn route(
        &mut self,
        availability: molten_fastpath_core::acceleration::compose::PathAvailability,
    ) -> molten_fastpath_core::acceleration::helm::RouteDecision;

    /// Measured telemetry at `tick` of the service's time port; a router that reads none ignores
    /// it.
    fn observe(&mut self, _tick: u64, _observations: &[molten_fastpath_core::acceleration::helm::gauge::Observation]) {}
}

/// The order-preserving buffer: proposals leave in exactly the order they entered.
#[derive(Debug, Default)]
pub struct FifoProposals {
    queue: std::collections::VecDeque<super::QueuedProposal>,
}

impl ProposalBuffer for FifoProposals {
    fn preserves_order(&self) -> bool {
        true
    }

    fn push(&mut self, proposal: super::QueuedProposal) {
        self.queue.push_back(proposal);
    }

    fn release(&mut self) -> Vec<super::QueuedProposal> {
        self.queue.drain(..).collect()
    }
}
