pub(super) const MAX_HOST_EVIDENCE_ITEMS: usize = 128;
pub(super) const LIFECYCLE_CALLBACK_BYTES: u64 = 0;
pub(super) const FIRST_SEQUENCE: u64 = 0;
pub(super) const EXECUTOR_ERROR_DIAGNOSTIC: &str = "executor-error";
pub(super) const OUTCOME_DENIED_DIAGNOSTIC: &str = "callback-outcome-denied";
pub(super) const GENERATION_INCREMENT: u64 = 1;
pub(super) const TRANSITION_EVIDENCE_ITEMS: usize = 2;
pub(super) const CALLBACK_FAILURE_EVIDENCE_ITEMS: usize = 3;
pub(super) const REPLACEMENT_EVIDENCE_ITEMS: usize = 7;

pub trait SystemExtensionExecutor {
    fn execution_profile(&self) -> super::ExecutionProfile;

    /// Classification of the latest executor error. An accepted, unresolved
    /// effect must return a non-retryable class rather than request a restart.
    fn failure_class(&self) -> super::FailureClass;

    /// Invoke admitted code. The host passes only canonical callback context;
    /// execution profiles own any stronger isolation or process boundary.
    fn invoke(&mut self, invocation: &super::CallbackInvocation)
    -> std::result::Result<super::CallbackOutcome, String>;

    fn commit_admitted_outcome(
        &mut self,
        invocation: &super::CallbackInvocation,
        outcome: &super::CallbackOutcome,
    ) -> std::result::Result<(), String>;
}

pub trait FabricEffectPort {
    fn route(
        &mut self,
        binding: &crate::fabric::CanonicalPortBinding,
        effect: &super::TypedEffectRequest,
    ) -> crate::fabric::BoundaryResult<super::PortEffectOutput>;
}

impl<T: SystemExtensionExecutor + ?Sized> SystemExtensionExecutor for Box<T> {
    fn execution_profile(&self) -> super::ExecutionProfile {
        (**self).execution_profile()
    }

    fn failure_class(&self) -> super::FailureClass {
        (**self).failure_class()
    }

    fn invoke(
        &mut self,
        invocation: &super::CallbackInvocation,
    ) -> std::result::Result<super::CallbackOutcome, String> {
        (**self).invoke(invocation)
    }

    fn commit_admitted_outcome(
        &mut self,
        invocation: &super::CallbackInvocation,
        outcome: &super::CallbackOutcome,
    ) -> std::result::Result<(), String> {
        (**self).commit_admitted_outcome(invocation, outcome)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispatchBudget {
    pub accounted_bytes: u64,
    pub logical_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Evidence {
    Lifecycle(super::LifecycleReceipt),
    Callback(super::CallbackReceipt),
    EffectCompletion(super::EffectCompletion),
    Migration(super::StateMigrationReceipt),
    Readiness(super::ServiceReadiness),
}

impl Evidence {
    pub fn evidence_ref(&self) -> &str {
        match self {
            Self::Lifecycle(receipt) => &receipt.receipt_ref,
            Self::Callback(receipt) => &receipt.receipt_ref,
            Self::EffectCompletion(receipt) => &receipt.completion_ref,
            Self::Migration(receipt) => &receipt.receipt_ref,
            Self::Readiness(receipt) => &receipt.readiness_ref,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DispatchResult {
    Executed {
        receipt: super::CallbackReceipt,
        outcome: super::CallbackOutcome,
        approved_effects: Vec<super::TypedEffectRequest>,
    },
    Deferred {
        decision: super::AdmissionDecision,
        usage: super::ResourceUsage,
    },
    Failed {
        receipt: super::CallbackReceipt,
        lifecycle: super::LifecycleReceipt,
    },
}

impl DispatchResult {
    pub fn require_executed(
        self,
        label: &str,
    ) -> crate::failures::Result<(super::CallbackReceipt, super::CallbackOutcome)> {
        match self {
            Self::Executed { receipt, outcome, .. } => Ok((receipt, outcome)),
            Self::Deferred { decision, .. } => Err(crate::failures::Failure::invalid_harness(format!(
                "system-extension {label} callback was deferred: {decision:?}"
            ))),
            Self::Failed { receipt, lifecycle } => Err(crate::failures::Failure::invalid_harness(format!(
                "system-extension {label} callback failed: callback={} lifecycle={} decision={} diagnostic={}",
                receipt.receipt_ref,
                lifecycle.receipt_ref,
                receipt.decision.as_str(),
                receipt.diagnostic().unwrap_or_else(|| "unrecorded".to_string())
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivationArtifacts {
    pub lifecycle_receipts: Vec<super::LifecycleReceipt>,
    pub callback_receipts: Vec<super::CallbackReceipt>,
    pub status: super::OperatorStatusRecord,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationReplacementArtifacts {
    pub begin: super::LifecycleReceipt,
    pub migration: super::StateMigrationReceipt,
    pub callback: super::CallbackReceipt,
    pub completion: super::LifecycleReceipt,
    pub status: super::OperatorStatusRecord,
}

pub struct Dispatcher<E: SystemExtensionExecutor> {
    pub(super) admitted: super::AdmittedManifest,
    pub(super) executor: E,
    pub(super) state: super::LifecycleState,
    pub(super) usage: super::ResourceUsage,
    pub(super) invocation_sequence: u64,
    pub(super) event_sequence: u64,
    pub(super) semantic_state_ref: Option<String>,
    pub(super) observations: std::collections::BTreeMap<super::CallbackKind, u64>,
    pub(super) execution_binding_refs: Vec<String>,
    pub(super) evidence: Vec<Evidence>,
    pub(super) last_lifecycle_ref: Option<String>,
}

pub struct RecoveredState {
    pub state: super::LifecycleState,
    pub usage: super::ResourceUsage,
    pub invocation_sequence: u64,
    pub event_sequence: u64,
    pub semantic_state_ref: Option<String>,
    pub last_lifecycle_ref: Option<String>,
}

pub(super) struct InvocationFailureInput<'a> {
    pub(super) invocation: &'a super::CallbackInvocation,
    pub(super) accounted_bytes: u64,
    pub(super) decision: super::CallbackExecutionDecision,
    pub(super) diagnostic: &'a str,
    pub(super) outcome: Option<&'a super::CallbackOutcome>,
    pub(super) failure_class: super::FailureClass,
}

pub(super) fn collect_artifacts(evidence: &[Evidence]) -> (Vec<super::LifecycleReceipt>, Vec<super::CallbackReceipt>) {
    let (mut lifecycle, mut callbacks) = (Vec::new(), Vec::new());
    for item in evidence {
        if let Evidence::Lifecycle(receipt) = item {
            lifecycle.push(receipt.clone());
        } else if let Evidence::Callback(receipt) = item {
            callbacks.push(receipt.clone());
        }
    }
    (lifecycle, callbacks)
}

pub(super) fn validation_error(label: &str, issues: &impl std::fmt::Debug) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("system-extension {label} denied: {issues:?}"))
}
