//! Cross-process session lifecycle: identity, phases, commands, and shell actions.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod planning;
mod steps;

pub use planning::*;

const NO_AUTOMATIC_RETRIES: u64 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossProcessSessionIdentity {
    pub session_ref: String,
    pub descriptor_ref: String,
    pub service_id: String,
    pub generation: u64,
    pub local_role: EndpointParticipantRole,
    pub expected_peer_context_ref: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CrossProcessSessionPhase {
    Planned,
    Dialing,
    Active,
    Queued,
    AwaitingAcknowledgement,
    Draining,
    Closing,
    Cleaning,
    Closed,
}

impl CrossProcessSessionPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Dialing => "dialing",
            Self::Active => "active",
            Self::Queued => "queued",
            Self::AwaitingAcknowledgement => "awaiting-acknowledgement",
            Self::Draining => "draining",
            Self::Closing => "closing",
            Self::Cleaning => "cleaning",
            Self::Closed => "closed",
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Closed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SessionTerminalClass {
    Clean,
    Cancelled,
    LocalRefusal,
    RemoteRefusal,
    Disconnect,
    Reset,
    Timeout,
    MalformedInput,
    Overload,
    AdapterFailure,
}

impl SessionTerminalClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Cancelled => "cancelled",
            Self::LocalRefusal => "local-refusal",
            Self::RemoteRefusal => "remote-refusal",
            Self::Disconnect => "disconnect",
            Self::Reset => "reset",
            Self::Timeout => "timeout",
            Self::MalformedInput => "malformed-input",
            Self::Overload => "overload",
            Self::AdapterFailure => "adapter-failure",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossProcessSessionState {
    pub identity: CrossProcessSessionIdentity,
    pub phase: CrossProcessSessionPhase,
    pub resources: EndpointResourceBounds,
    pub queued_bytes: u64,
    pub inflight_bytes: u64,
    pub frames_submitted: u64,
    pub frames_acknowledged: u64,
    pub frames_received: u64,
    pub delivery: DeliveryOutcome,
    pub retry: RetryDisposition,
    pub automatic_retry_count: u64,
    pub terminal_class: Option<SessionTerminalClass>,
    pub cleanup_evidence_ref: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CrossProcessSessionCommandKind {
    BeginDial,
    BeginAccept,
    Established,
    QueueFrame,
    FrameSubmitted,
    AcknowledgeFrame,
    ReceiveFrame,
    BeginDrain,
    Close,
    BeginCleanup,
    CompleteCleanup,
    Cancel,
    Fail,
}

impl CrossProcessSessionCommandKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BeginDial => "begin-dial",
            Self::BeginAccept => "begin-accept",
            Self::Established => "established",
            Self::QueueFrame => "queue-frame",
            Self::FrameSubmitted => "frame-submitted",
            Self::AcknowledgeFrame => "acknowledge-frame",
            Self::ReceiveFrame => "receive-frame",
            Self::BeginDrain => "begin-drain",
            Self::Close => "close",
            Self::BeginCleanup => "begin-cleanup",
            Self::CompleteCleanup => "complete-cleanup",
            Self::Cancel => "cancel",
            Self::Fail => "fail",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CrossProcessSessionCommand {
    BeginDial {
        observed_descriptor_ref: String,
        callback_generation: u64,
    },
    BeginAccept {
        observed_descriptor_ref: String,
        callback_generation: u64,
    },
    Established {
        observed_peer_context_ref: String,
        callback_generation: u64,
    },
    QueueFrame {
        payload_bytes: u64,
        callback_generation: u64,
    },
    FrameSubmitted {
        payload_bytes: u64,
        callback_generation: u64,
    },
    AcknowledgeFrame {
        payload_bytes: u64,
        callback_generation: u64,
    },
    ReceiveFrame {
        payload_bytes: u64,
        callback_generation: u64,
    },
    BeginDrain,
    Close,
    BeginCleanup,
    CompleteCleanup {
        cleanup_evidence_ref: String,
    },
    Cancel,
    Fail {
        class: SessionTerminalClass,
        delivery_definitive: bool,
    },
}

impl CrossProcessSessionCommand {
    pub const fn kind(&self) -> CrossProcessSessionCommandKind {
        match self {
            Self::BeginDial { .. } => CrossProcessSessionCommandKind::BeginDial,
            Self::BeginAccept { .. } => CrossProcessSessionCommandKind::BeginAccept,
            Self::Established { .. } => CrossProcessSessionCommandKind::Established,
            Self::QueueFrame { .. } => CrossProcessSessionCommandKind::QueueFrame,
            Self::FrameSubmitted { .. } => CrossProcessSessionCommandKind::FrameSubmitted,
            Self::AcknowledgeFrame { .. } => CrossProcessSessionCommandKind::AcknowledgeFrame,
            Self::ReceiveFrame { .. } => CrossProcessSessionCommandKind::ReceiveFrame,
            Self::BeginDrain => CrossProcessSessionCommandKind::BeginDrain,
            Self::Close => CrossProcessSessionCommandKind::Close,
            Self::BeginCleanup => CrossProcessSessionCommandKind::BeginCleanup,
            Self::CompleteCleanup { .. } => CrossProcessSessionCommandKind::CompleteCleanup,
            Self::Cancel => CrossProcessSessionCommandKind::Cancel,
            Self::Fail { .. } => CrossProcessSessionCommandKind::Fail,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionShellAction {
    None,
    Dial,
    Accept,
    DeliverEstablished,
    QueueFrame,
    WriteFrame,
    DeliverAcknowledgement,
    DeliverFrame,
    StopNewFrames,
    CloseConnection,
    PersistCleanup,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossProcessSessionTransition {
    pub next: CrossProcessSessionState,
    pub action: SessionShellAction,
}

fn validate_frame_size(
    state: &CrossProcessSessionState,
    payload_bytes: u64,
) -> Result<(), Vec<CrossProcessTransportIssue>> {
    if payload_bytes == 0 || payload_bytes > state.resources.max_frame_bytes {
        Err(vec![CrossProcessTransportIssue::SessionFrameLimitExceeded])
    } else {
        Ok(())
    }
}

fn validate_session_callback(
    state: &CrossProcessSessionState,
    callback_generation: u64,
) -> Result<(), Vec<CrossProcessTransportIssue>> {
    if callback_generation == state.identity.generation {
        Ok(())
    } else {
        Err(vec![CrossProcessTransportIssue::StaleSessionCallback])
    }
}

fn require_session_phase(
    state: &CrossProcessSessionState,
    command: CrossProcessSessionCommandKind,
    allowed: &[CrossProcessSessionPhase],
) -> Result<(), Vec<CrossProcessTransportIssue>> {
    if allowed.contains(&state.phase) {
        Ok(())
    } else {
        Err(vec![CrossProcessTransportIssue::InvalidSessionTransition {
            from: state.phase,
            command,
        }])
    }
}

fn delivery_after_terminal(state: &CrossProcessSessionState, delivery_definitive: bool) -> DeliveryOutcome {
    if delivery_definitive {
        DeliveryOutcome::NotDelivered
    } else if state.inflight_bytes != 0 || state.phase == CrossProcessSessionPhase::AwaitingAcknowledgement {
        DeliveryOutcome::Uncertain
    } else {
        DeliveryOutcome::NotAttempted
    }
}

fn retry_for_delivery(delivery: DeliveryOutcome) -> RetryDisposition {
    if delivery == DeliveryOutcome::Uncertain {
        RetryDisposition::UnsafeWithoutReconciliation
    } else {
        RetryDisposition::HigherLevelPolicyRequired
    }
}

fn applied_session(
    state: &CrossProcessSessionState,
    phase: CrossProcessSessionPhase,
    action: SessionShellAction,
) -> Result<CrossProcessSessionTransition, Vec<CrossProcessTransportIssue>> {
    let mut next = state.clone();
    next.phase = phase;
    Ok(CrossProcessSessionTransition { next, action })
}
