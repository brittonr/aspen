use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CancelTarget {
    Session(ScopedTransportId),
    Stream {
        session_id: ScopedTransportId,
        stream_id: ScopedTransportId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TransportCommand {
    Register {
        operation_id: String,
        descriptor: ProtocolDescriptor,
    },
    TransferOwnership {
        operation_id: String,
        descriptor: ProtocolDescriptor,
        prior_generation: u64,
        cleanup_evidence_ref: String,
    },
    BeginDrain {
        operation_id: String,
        alpn: String,
        service_id: String,
        generation: u64,
    },
    CleanupListener {
        operation_id: String,
        alpn: String,
        service_id: String,
        generation: u64,
        cleanup_evidence_ref: String,
    },
    OpenSession {
        operation_id: String,
        session_id: ScopedTransportId,
        alpn: String,
        direction: SessionDirection,
        peer: PeerIdentityRefs,
        observed_tick: u64,
        deadline_tick: u64,
    },
    OpenStream {
        operation_id: String,
        session_id: ScopedTransportId,
        stream_id: ScopedTransportId,
        direction: StreamDirection,
        initial_credit_bytes: u64,
    },
    SendFrame {
        operation_id: String,
        session_id: ScopedTransportId,
        stream_id: ScopedTransportId,
        payload_ref: String,
        payload_bytes: u64,
        observed_tick: u64,
    },
    ReceiveFrame {
        operation_id: String,
        session_id: ScopedTransportId,
        stream_id: ScopedTransportId,
        payload_ref: String,
        payload_bytes: u64,
        sequence: u64,
        observed_tick: u64,
    },
    AcknowledgeFrame {
        operation_id: String,
        session_id: ScopedTransportId,
        stream_id: ScopedTransportId,
        payload_bytes: u64,
    },
    SendDatagram {
        operation_id: String,
        session_id: ScopedTransportId,
        payload_ref: String,
        payload_bytes: u64,
        observed_tick: u64,
    },
    CompleteDatagram {
        operation_id: String,
        session_id: ScopedTransportId,
        payload_bytes: u64,
        delivered: bool,
    },
    GrantCredit {
        operation_id: String,
        session_id: ScopedTransportId,
        stream_id: ScopedTransportId,
        credit_bytes: u64,
    },
    HalfCloseStream {
        operation_id: String,
        session_id: ScopedTransportId,
        stream_id: ScopedTransportId,
        send_direction: bool,
    },
    CloseStream {
        operation_id: String,
        session_id: ScopedTransportId,
        stream_id: ScopedTransportId,
    },
    CloseSession {
        operation_id: String,
        session_id: ScopedTransportId,
    },
    Cancel {
        operation_id: String,
        target: CancelTarget,
    },
    FailSession {
        operation_id: String,
        session_id: ScopedTransportId,
        class: TransportFailureClass,
        delivery_definitive: bool,
    },
}

impl TransportCommand {
    pub fn generation(&self) -> u64 {
        match self {
            Self::Register { descriptor, .. } | Self::TransferOwnership { descriptor, .. } => descriptor.generation,
            Self::BeginDrain { generation, .. } | Self::CleanupListener { generation, .. } => *generation,
            Self::OpenSession { session_id, .. }
            | Self::OpenStream { session_id, .. }
            | Self::SendFrame { session_id, .. }
            | Self::ReceiveFrame { session_id, .. }
            | Self::AcknowledgeFrame { session_id, .. }
            | Self::SendDatagram { session_id, .. }
            | Self::CompleteDatagram { session_id, .. }
            | Self::GrantCredit { session_id, .. }
            | Self::HalfCloseStream { session_id, .. }
            | Self::CloseStream { session_id, .. }
            | Self::CloseSession { session_id, .. }
            | Self::FailSession { session_id, .. } => session_id.generation,
            Self::Cancel { target, .. } => match target {
                CancelTarget::Session(session_id) | CancelTarget::Stream { session_id, .. } => session_id.generation,
            },
        }
    }

    pub fn operation_id(&self) -> &str {
        match self {
            Self::Register { operation_id, .. }
            | Self::TransferOwnership { operation_id, .. }
            | Self::BeginDrain { operation_id, .. }
            | Self::CleanupListener { operation_id, .. }
            | Self::OpenSession { operation_id, .. }
            | Self::OpenStream { operation_id, .. }
            | Self::SendFrame { operation_id, .. }
            | Self::ReceiveFrame { operation_id, .. }
            | Self::AcknowledgeFrame { operation_id, .. }
            | Self::SendDatagram { operation_id, .. }
            | Self::CompleteDatagram { operation_id, .. }
            | Self::GrantCredit { operation_id, .. }
            | Self::HalfCloseStream { operation_id, .. }
            | Self::CloseStream { operation_id, .. }
            | Self::CloseSession { operation_id, .. }
            | Self::Cancel { operation_id, .. }
            | Self::FailSession { operation_id, .. } => operation_id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TransportTransitionDecision {
    Applied,
    Backpressured,
}

impl TransportTransitionDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Backpressured => "backpressured",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportTransition {
    pub next: TransportState,
    pub decision: TransportTransitionDecision,
    pub events: Vec<TransportEvent>,
    pub automatic_retry_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OuterFrameObservation {
    pub payload_ref: String,
    pub payload_bytes: u64,
}
