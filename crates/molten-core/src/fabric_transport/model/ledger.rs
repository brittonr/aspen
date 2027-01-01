use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedTransportId {
    pub opaque_ref: String,
    pub service_id: String,
    pub generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerIdentityRefs {
    pub transport_identity_ref: String,
    pub membership_ref: Option<String>,
    pub application_principal_ref: Option<String>,
    pub trust_decision_ref: Option<String>,
    pub capability_authority_ref: Option<String>,
    pub bootstrap_policy_ref: Option<String>,
}

impl PeerIdentityRefs {
    pub fn has_service_authority(&self) -> bool {
        let has_normal_admission = self.membership_ref.is_some()
            && self.application_principal_ref.is_some()
            && self.trust_decision_ref.is_some()
            && self.capability_authority_ref.is_some();
        has_normal_admission || self.bootstrap_policy_ref.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SessionDirection {
    Outbound,
    Inbound,
}

impl SessionDirection {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Outbound => "outbound",
            Self::Inbound => "inbound",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SessionPhase {
    Active,
    Draining,
    Closed,
    Cancelled,
    Failed,
}

impl SessionPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Draining => "draining",
            Self::Closed => "closed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Closed | Self::Cancelled | Self::Failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum StreamDirection {
    Bidirectional,
    SendOnly,
    ReceiveOnly,
}

impl StreamDirection {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bidirectional => "bidirectional",
            Self::SendOnly => "send-only",
            Self::ReceiveOnly => "receive-only",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum StreamPhase {
    Open,
    SendHalfClosed,
    ReceiveHalfClosed,
    Closed,
    Reset,
    Cancelled,
}

impl StreamPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::SendHalfClosed => "send-half-closed",
            Self::ReceiveHalfClosed => "receive-half-closed",
            Self::Closed => "closed",
            Self::Reset => "reset",
            Self::Cancelled => "cancelled",
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Closed | Self::Reset | Self::Cancelled)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportStream {
    pub id: ScopedTransportId,
    pub direction: StreamDirection,
    pub phase: StreamPhase,
    pub send_credit_bytes: u64,
    pub inflight_bytes: u64,
    pub next_send_sequence: u64,
    pub next_receive_sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportSession {
    pub id: ScopedTransportId,
    pub protocol_id: String,
    pub alpn: String,
    pub direction: SessionDirection,
    pub phase: SessionPhase,
    pub peer: PeerIdentityRefs,
    pub streams: alloc::collections::BTreeMap<String, TransportStream>,
    pub queued_events: u64,
    pub queued_bytes: u64,
    pub inflight_bytes: u64,
    pub deadline_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportCounters {
    pub registrations: u64,
    pub ownership_transfers: u64,
    pub sessions_opened: u64,
    pub streams_opened: u64,
    pub frames_submitted: u64,
    pub frames_received: u64,
    pub datagrams_submitted: u64,
    pub failures: u64,
    pub cancellations: u64,
}

impl TransportCounters {
    /// Counters with every total at zero; the explicit form of the default value.
    pub const fn new() -> Self {
        Self {
            registrations: 0,
            ownership_transfers: 0,
            sessions_opened: 0,
            streams_opened: 0,
            frames_submitted: 0,
            frames_received: 0,
            datagrams_submitted: 0,
            failures: 0,
            cancellations: 0,
        }
    }
}

impl Default for TransportCounters {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportState {
    pub protocols: alloc::collections::BTreeMap<String, RegisteredProtocol>,
    pub sessions: alloc::collections::BTreeMap<String, TransportSession>,
    pub counters: TransportCounters,
}

impl TransportState {
    /// State with no registered protocols, no sessions, and zero counters.
    pub const fn new() -> Self {
        Self {
            protocols: alloc::collections::BTreeMap::new(),
            sessions: alloc::collections::BTreeMap::new(),
            counters: TransportCounters::new(),
        }
    }
}

impl Default for TransportState {
    fn default() -> Self {
        Self::new()
    }
}
