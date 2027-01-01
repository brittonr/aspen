use super::*;

pub(super) const STATUS_RECORD: &str = "native-host-status-v2";
pub(super) const CLAIM_LEVEL: &str = "local-live-materialized-values-pilot";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Host(String),
    Journal(Error),
    Executor(CallbackFailure),
    StatePoisoned,
    Admission(Vec<GuestDaemonIssue>),
    MissingCheckpoint,
}

impl From<crate::failures::Failure> for Failure {
    fn from(error: crate::failures::Failure) -> Self {
        Self::Host(error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngressResult {
    pub admission: GuestIngressAdmission,
    pub dispatch: DispatchResult,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalStatus {
    pub status_ref: String,
    pub claim_level: String,
    pub operator: OperatorStatusRecord,
    pub recovery: Vec<GuestRestoreInventory>,
    pub non_claims: Vec<GuestDaemonNonClaim>,
}

pub trait NativeServiceIngressPort {
    type Error;

    fn submit(
        &mut self,
        ingress: &GuestIngressEnvelope,
        logical_tick: u64,
    ) -> std::result::Result<IngressResult, Self::Error>;
}

pub struct Client<'a, T: NativeServiceIngressPort> {
    port: &'a mut T,
}

impl<'a, T: NativeServiceIngressPort> Client<'a, T> {
    pub fn new(port: &'a mut T) -> Self {
        Self { port }
    }

    pub fn submit(
        &mut self,
        ingress: &GuestIngressEnvelope,
        logical_tick: u64,
    ) -> std::result::Result<IngressResult, T::Error> {
        self.port.submit(ingress, logical_tick)
    }
}

/// Lock ordering: acquire `journal` before `instance` when both are needed; never reverse.
pub struct Supervisor<P, J>
where
    P: crate::fabric_execution::ExecutionFabricPort,
    J: NativeHostJournal,
{
    pub(super) profile: AdmittedGuestDaemonProfile,
    pub(super) executable: AdmittedGuestExecutable,
    pub(super) journal: std::sync::Arc<std::sync::Mutex<J>>,
    pub(super) instance: std::sync::Arc<std::sync::Mutex<GuestInstanceRecord>>,
    pub(super) host: Dispatcher<Process<P, J>>,
}

/// The admitted native host profile, executable evidence, and manifest a native service is built
/// from.
pub struct AdmissionSet {
    pub profile: AdmittedGuestDaemonProfile,
    pub executable: AdmittedGuestExecutable,
    pub admitted: AdmittedManifest,
}
