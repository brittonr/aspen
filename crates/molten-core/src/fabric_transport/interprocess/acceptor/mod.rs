//! Cross-process listener lifecycle: identity, phases, commands, and shell actions.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod planning;
mod steps;

pub use planning::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossProcessListenerIdentity {
    pub listener_identity_ref: String,
    pub descriptor_ref: String,
    pub profile_id: String,
    pub protocol_id: String,
    pub alpn: String,
    pub extension_id: String,
    pub service_id: String,
    pub generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CrossProcessListenerPhase {
    Planned,
    Starting,
    Ready,
    Draining,
    Closing,
    Cleaning,
    Closed,
    Replaced,
}

impl CrossProcessListenerPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Draining => "draining",
            Self::Closing => "closing",
            Self::Cleaning => "cleaning",
            Self::Closed => "closed",
            Self::Replaced => "replaced",
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Closed | Self::Replaced)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ListenerDrainReason {
    OperatorRequest,
    Cancellation,
    RegistrationRevoked,
    CapabilityRevoked,
    ProfileRevoked,
    AdapterFailure,
    Replacement,
}

impl ListenerDrainReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OperatorRequest => "operator-request",
            Self::Cancellation => "cancellation",
            Self::RegistrationRevoked => "registration-revoked",
            Self::CapabilityRevoked => "capability-revoked",
            Self::ProfileRevoked => "profile-revoked",
            Self::AdapterFailure => "adapter-failure",
            Self::Replacement => "replacement",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ListenerTerminalClass {
    Clean,
    Cancelled,
    Revoked,
    Failed,
    Replaced,
}

impl ListenerTerminalClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Cancelled => "cancelled",
            Self::Revoked => "revoked",
            Self::Failed => "failed",
            Self::Replaced => "replaced",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossProcessListenerState {
    pub identity: CrossProcessListenerIdentity,
    pub phase: CrossProcessListenerPhase,
    pub max_sessions: u64,
    pub active_sessions: u64,
    pub accepted_sessions: u64,
    pub drain_reason: Option<ListenerDrainReason>,
    pub terminal_class: Option<ListenerTerminalClass>,
    pub cleanup_evidence_ref: Option<String>,
}

impl CrossProcessListenerState {
    pub const fn is_ready(&self) -> bool {
        matches!(self.phase, CrossProcessListenerPhase::Ready)
    }

    pub const fn is_terminal(&self) -> bool {
        self.phase.is_terminal()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListenerReadinessObservation {
    pub endpoint_setup: bool,
    pub exact_alpn_active: bool,
    pub registration_owned: bool,
    pub transport_capability_active: bool,
    pub protocol_capability_active: bool,
    pub profile_active: bool,
}

impl ListenerReadinessObservation {
    pub const fn fully_ready() -> Self {
        Self {
            endpoint_setup: true,
            exact_alpn_active: true,
            registration_owned: true,
            transport_capability_active: true,
            protocol_capability_active: true,
            profile_active: true,
        }
    }

    pub const fn is_ready(self) -> bool {
        self.endpoint_setup
            && self.exact_alpn_active
            && self.registration_owned
            && self.transport_capability_active
            && self.protocol_capability_active
            && self.profile_active
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CrossProcessListenerCommandKind {
    Start,
    MarkReady,
    AcceptSession,
    SessionTerminal,
    BeginDrain,
    Close,
    BeginCleanup,
    CompleteCleanup,
    Cancel,
    Fail,
    Replace,
}

impl CrossProcessListenerCommandKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::MarkReady => "mark-ready",
            Self::AcceptSession => "accept-session",
            Self::SessionTerminal => "session-terminal",
            Self::BeginDrain => "begin-drain",
            Self::Close => "close",
            Self::BeginCleanup => "begin-cleanup",
            Self::CompleteCleanup => "complete-cleanup",
            Self::Cancel => "cancel",
            Self::Fail => "fail",
            Self::Replace => "replace",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CrossProcessListenerCommand {
    Start,
    MarkReady(ListenerReadinessObservation),
    AcceptSession {
        callback_generation: u64,
    },
    SessionTerminal {
        callback_generation: u64,
    },
    BeginDrain {
        reason: ListenerDrainReason,
    },
    Close,
    BeginCleanup,
    CompleteCleanup {
        cleanup_evidence_ref: String,
    },
    Cancel,
    Fail,
    Replace {
        replacement_generation: u64,
        cleanup_evidence_ref: String,
    },
}

impl CrossProcessListenerCommand {
    pub const fn kind(&self) -> CrossProcessListenerCommandKind {
        match self {
            Self::Start => CrossProcessListenerCommandKind::Start,
            Self::MarkReady(_) => CrossProcessListenerCommandKind::MarkReady,
            Self::AcceptSession { .. } => CrossProcessListenerCommandKind::AcceptSession,
            Self::SessionTerminal { .. } => CrossProcessListenerCommandKind::SessionTerminal,
            Self::BeginDrain { .. } => CrossProcessListenerCommandKind::BeginDrain,
            Self::Close => CrossProcessListenerCommandKind::Close,
            Self::BeginCleanup => CrossProcessListenerCommandKind::BeginCleanup,
            Self::CompleteCleanup { .. } => CrossProcessListenerCommandKind::CompleteCleanup,
            Self::Cancel => CrossProcessListenerCommandKind::Cancel,
            Self::Fail => CrossProcessListenerCommandKind::Fail,
            Self::Replace { .. } => CrossProcessListenerCommandKind::Replace,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerShellAction {
    None,
    BindEndpoint,
    PublishDescriptor,
    AcceptSession,
    StopAccepting,
    CloseEndpoint,
    PersistCleanup,
    FenceReplacement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossProcessListenerTransition {
    pub next: CrossProcessListenerState,
    pub action: ListenerShellAction,
}
