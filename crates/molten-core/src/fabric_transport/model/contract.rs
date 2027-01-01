use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum TransportAdapterKind {
    IrohLive,
    DeterministicSimulation,
}

impl TransportAdapterKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IrohLive => "iroh-live",
            Self::DeterministicSimulation => "deterministic-simulation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum TransportCapability {
    BidirectionalStreams,
    UnidirectionalStreams,
    Datagrams,
}

impl TransportCapability {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BidirectionalStreams => "bidirectional-streams",
            Self::UnidirectionalStreams => "unidirectional-streams",
            Self::Datagrams => "datagrams",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportLimits {
    pub max_listeners: u64,
    pub max_sessions: u64,
    pub max_streams_per_session: u64,
    pub max_frame_bytes: u64,
    pub max_datagram_bytes: u64,
    pub max_queued_events: u64,
    pub max_queued_bytes: u64,
    pub max_inflight_bytes: u64,
    pub operation_deadline_ticks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportProfile {
    pub schema: String,
    pub profile_id: String,
    pub profile_ref: String,
    pub adapter_kind: TransportAdapterKind,
    pub capabilities: Vec<TransportCapability>,
    pub limits: TransportLimits,
    pub non_claims: Vec<TransportNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramingProfile {
    pub profile_id: String,
    pub profile_ref: String,
    pub max_frame_bytes: u64,
    pub length_prefix_bytes: u64,
    pub payload_hash_required: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ListenerCleanupPolicy {
    Immediate,
    BoundedDrain { grace_ticks: u64 },
}

impl ListenerCleanupPolicy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Immediate => "immediate",
            Self::BoundedDrain { .. } => "bounded-drain",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolDescriptor {
    pub schema: String,
    pub protocol_id: String,
    pub version: String,
    pub alpn: String,
    pub extension_id: String,
    pub service_id: String,
    pub generation: u64,
    pub listener_limit: u64,
    pub requested_capabilities: Vec<TransportCapability>,
    pub framing: FramingProfile,
    pub cleanup_policy: ListenerCleanupPolicy,
    pub registration_authority_ref: String,
    pub profile_ref: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ProtocolRegistrationPhase {
    Active,
    Draining,
}

impl ProtocolRegistrationPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Draining => "draining",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredProtocol {
    pub descriptor: ProtocolDescriptor,
    pub phase: ProtocolRegistrationPhase,
    pub latest_evidence_ref: Option<String>,
}
