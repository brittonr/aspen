//! Closed vocabularies the runtime predicates record in their receipts.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PredicateDecision {
    Pass,
    Deny,
}

impl PredicateDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TurnOutcome {
    Committed,
    RolledBack,
    Denied,
    Failed,
}

impl TurnOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Committed => "committed",
            Self::RolledBack => "rolled-back",
            Self::Denied => "denied",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RuntimePromiseStatus {
    Pending,
    Resolved,
    Broken,
    Cancelled,
    TimedOut,
}

impl RuntimePromiseStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Resolved => "resolved",
            Self::Broken => "broken",
            Self::Cancelled => "cancelled",
            Self::TimedOut => "timed-out",
        }
    }

    pub fn is_terminal(self) -> bool {
        !matches!(self, Self::Pending)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RuntimePromiseUseKind {
    ResolvedValue,
    PipelineForward,
}

impl RuntimePromiseUseKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ResolvedValue => "resolved-value",
            Self::PipelineForward => "pipeline-forward",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RuntimeActormapTransactionOutcome {
    Committed,
    RolledBack,
}

impl RuntimeActormapTransactionOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Committed => "committed",
            Self::RolledBack => "rolled-back",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RuntimeReferenceKind {
    Near,
    Far,
}

impl RuntimeReferenceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Near => "near",
            Self::Far => "far",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RuntimeReferenceCallMode {
    Synchronous,
    Asynchronous,
}

impl RuntimeReferenceCallMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Synchronous => "synchronous",
            Self::Asynchronous => "asynchronous",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RuntimeObjectAuthorityKind {
    Filesystem,
    Network,
    Clock,
    Process,
    Dataspace,
    Store,
    Blob,
    Consensus,
    Choreography,
    HostResource,
}

impl RuntimeObjectAuthorityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Filesystem => "filesystem",
            Self::Network => "network",
            Self::Clock => "clock",
            Self::Process => "process",
            Self::Dataspace => "dataspace",
            Self::Store => "store",
            Self::Blob => "blob",
            Self::Consensus => "consensus",
            Self::Choreography => "choreography",
            Self::HostResource => "host-resource",
        }
    }
}
