use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DeliveryOutcome {
    NotAttempted,
    Pending,
    Delivered,
    NotDelivered,
    Uncertain,
}

impl DeliveryOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotAttempted => "not-attempted",
            Self::Pending => "pending",
            Self::Delivered => "delivered",
            Self::NotDelivered => "not-delivered",
            Self::Uncertain => "uncertain",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RetryDisposition {
    NotApplicable,
    HigherLevelPolicyRequired,
    UnsafeWithoutReconciliation,
}

impl RetryDisposition {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotApplicable => "not-applicable",
            Self::HigherLevelPolicyRequired => "higher-level-policy-required",
            Self::UnsafeWithoutReconciliation => "unsafe-without-reconciliation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TransportFailureClass {
    LocalRefusal,
    RemoteRefusal,
    Disconnect,
    Reset,
    Timeout,
    Partition,
    MalformedInput,
    Overload,
    Cancellation,
    AdapterFailure,
}

impl TransportFailureClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LocalRefusal => "local-refusal",
            Self::RemoteRefusal => "remote-refusal",
            Self::Disconnect => "disconnect",
            Self::Reset => "reset",
            Self::Timeout => "timeout",
            Self::Partition => "partition",
            Self::MalformedInput => "malformed-input",
            Self::Overload => "overload",
            Self::Cancellation => "cancellation",
            Self::AdapterFailure => "adapter-failure",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TransportEventKind {
    ProtocolRegistered,
    ProtocolOwnershipTransferred,
    ListenerDraining,
    ListenerCleaned,
    SessionEstablished,
    StreamOpened,
    FrameSubmitted,
    FrameReceived,
    FrameAcknowledged,
    DatagramSubmitted,
    DatagramCompleted,
    CreditGranted,
    Backpressured,
    StreamHalfClosed,
    StreamClosed,
    SessionClosed,
    Cancelled,
    Failed,
}

impl TransportEventKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProtocolRegistered => "protocol-registered",
            Self::ProtocolOwnershipTransferred => "protocol-ownership-transferred",
            Self::ListenerDraining => "listener-draining",
            Self::ListenerCleaned => "listener-cleaned",
            Self::SessionEstablished => "session-established",
            Self::StreamOpened => "stream-opened",
            Self::FrameSubmitted => "frame-submitted",
            Self::FrameReceived => "frame-received",
            Self::FrameAcknowledged => "frame-acknowledged",
            Self::DatagramSubmitted => "datagram-submitted",
            Self::DatagramCompleted => "datagram-completed",
            Self::CreditGranted => "credit-granted",
            Self::Backpressured => "backpressured",
            Self::StreamHalfClosed => "stream-half-closed",
            Self::StreamClosed => "stream-closed",
            Self::SessionClosed => "session-closed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportEvent {
    pub kind: TransportEventKind,
    pub operation_id: String,
    pub protocol_id: String,
    pub session_id: Option<String>,
    pub stream_id: Option<String>,
    pub generation: u64,
    pub sequence: Option<u64>,
    pub payload_ref: Option<String>,
    pub payload_bytes: u64,
    pub peer: Option<PeerIdentityRefs>,
    pub failure: Option<TransportFailureClass>,
    pub delivery: DeliveryOutcome,
    pub retry: RetryDisposition,
    pub terminal: bool,
}
