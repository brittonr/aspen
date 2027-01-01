mod model;

pub use self::model::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortFailureKind {
    ProfileUnavailable,
    ResolutionDenied,
    RejectedBeforeStart,
    UnknownAfterStart,
    OutputPublication,
    ReceiptConstruction,
    /// The exact operation and generation already carry unknown or terminal evidence; nothing was
    /// spawned.
    DuplicateOperation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortFailure {
    pub kind: PortFailureKind,
    pub operation_ref: String,
    pub diagnostic_code: &'static str,
    pub detail: String,
    pub process_observation: Option<ProcessObservation>,
    pub receipt: Option<super::Receipt>,
    pub non_claims: Vec<super::RunnerNonClaim>,
}

pub type PortResult<T> = Result<T, Box<PortFailure>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconciliationStatus {
    DefinitePreStartFailure,
    Terminal { receipt_ref: String },
    UnknownRequiresReconciliation,
    NotFound,
}

// r[impl molten.fabric_execution.port_contract]
pub trait ExecutionFabricPort {
    fn profile(&self) -> &super::Profile;

    fn execute(
        &mut self,
        request: &super::Request,
        resolved: &ResolvedContext,
        cancellation: Option<&std::sync::atomic::AtomicBool>,
    ) -> PortResult<super::Receipt>;

    fn reconcile(&self, operation_ref: &str, generation: u64) -> ReconciliationStatus;
}
