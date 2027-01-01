use super::*;
pub(super) use crate::fabric_execution::*;

pub(super) const CALLBACK_DIAGNOSTIC_CODE: &str = "native-callback-process-denied";
pub(super) const CALLBACK_WIRE_CODE: &str = "native-callback-wire-denied";
pub(super) const CALLBACK_VALUE_CODE: &str = "native-callback-value-denied";
pub(super) const CALLBACK_JOURNAL_CODE: &str = "native-callback-journal-failed";
pub(super) const CALLBACK_LOCK_CODE: &str = "native-callback-state-poisoned";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionTemplate {
    pub host_profile: AdmittedNativeHostProfile,
    pub executable: AdmittedNativeExecutable,
    pub admitted: AdmittedManifest,
    pub request: ExecutionRequest,
    pub authority: ExecutionAuthorityFacts,
    pub resources: ExecutionResourceGrant,
    pub resolved: ResolvedContext,
    pub context: CallbackContext,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvocationObservation {
    pub envelope_ref: String,
    pub operation_ref: String,
    pub execution_receipt_ref: Option<String>,
    pub lifecycle: ExecutionLifecycleState,
    pub diagnostic_code: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CallbackFailure {
    Journal(Error),
    StatePoisoned,
    Execution(Box<PortFailure>),
    ProcessObservation(&'static str),
    Value(ValuePortFailure),
    Wire(String),
    Admission(String),
}

impl CallbackFailure {
    /// The bounded failure detail that belongs beside the code in an operator receipt.
    ///
    /// A code alone says which check refused a callback; the port's own detail says why, and it is
    /// already bounded by the execution evidence it came from.
    pub fn detail(&self) -> String {
        match self {
            Self::Execution(failure) => failure.detail.clone(),
            Self::ProcessObservation(detail) => (*detail).to_string(),
            Self::Wire(detail) | Self::Admission(detail) => detail.clone(),
            Self::Journal(error) => format!("{error:?}"),
            Self::StatePoisoned => "executor state poisoned".to_string(),
            Self::Value(_) => "materialized value denied".to_string(),
        }
    }

    pub const fn diagnostic_code(&self) -> &'static str {
        match self {
            Self::Journal(_) => CALLBACK_JOURNAL_CODE,
            Self::StatePoisoned => CALLBACK_LOCK_CODE,
            Self::Execution(_) | Self::ProcessObservation(_) => CALLBACK_DIAGNOSTIC_CODE,
            Self::Value(_) => CALLBACK_VALUE_CODE,
            Self::Wire(_) | Self::Admission(_) => CALLBACK_WIRE_CODE,
        }
    }
}

pub struct Process<P, J>
where
    P: ExecutionFabricPort,
    J: NativeHostJournal,
{
    pub(super) port: P,
    pub(super) journal: std::sync::Arc<std::sync::Mutex<J>>,
    pub(super) values: SharedCallbackValuePort,
    pub(super) instance: std::sync::Arc<std::sync::Mutex<NativeInstanceRecord>>,
    pub(super) template: ExecutionTemplate,
    pub(super) cancellation: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) observations: Vec<InvocationObservation>,
}

pub(super) struct CallbackCompletionInput<'a> {
    pub(super) operation_ref: &'a str,
    pub(super) envelope_ref: &'a str,
    pub(super) invocation: &'a CallbackInvocation,
    pub(super) state: NativeOperationState,
    pub(super) terminal_ref: Option<String>,
    pub(super) execution_receipt_ref: Option<String>,
    pub(super) lifecycle: ExecutionLifecycleState,
    pub(super) diagnostic_code: Option<&'static str>,
}
