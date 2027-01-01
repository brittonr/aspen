use super::*;

pub const IROH_SECRET_KEY_BYTES: usize = 32;
pub const CROSS_PROCESS_FRAME_PREFIX_BYTES: usize = 8;
/// Static bound on the remote endpoints one listener admits.
pub const MAX_LISTENER_ADMITTED_PEERS: usize = 64;

pub(in crate::cross_process::quic) const IROH_CLOSE_CODE: u8 = 0;
pub(in crate::cross_process::quic) const IROH_REFUSED_CLOSE_CODE: u8 = 1;
pub(in crate::cross_process::quic) const CLIENT_CLOSE_REASON: &[u8] = b"cross-process-client-complete";
pub(in crate::cross_process::quic) const UNADMITTED_PEER_CLOSE_REASON: &[u8] = b"cross-process-peer-not-admitted";
pub(in crate::cross_process::quic) const FRAME_DOMAIN: &str = "molten.fabric.transport.cross-process-frame.v1";
pub(in crate::cross_process::quic) const CLEANUP_DOMAIN: &str = "molten.fabric.transport.cross-process-cleanup.v1";

/// Authority to bind one Iroh endpoint. Every capability may bind explicit loopback addresses.
/// Only a capability extended by a typed [`UnicastBindAdmission`]
/// ([`EndpointCapability::with_admitted_unicast_bind`]) or by the test-built guest may also bind
/// its one admitted unicast IP, so the default cross-process profile stays loopback-only.
#[derive(Clone)]
pub struct EndpointCapability {
    pub(crate) secret_key: iroh::SecretKey,
    pub(in crate::cross_process::quic) capability_ref: String,
    pub(in crate::cross_process::quic) unicast_bind: Option<UnicastBind>,
}

/// One admitted non-loopback unicast IP. An operator admission fixes the listener port and names
/// its admission reference; the test-built guest admits the IP on any nonzero listener port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::cross_process::quic) struct UnicastBind {
    pub(in crate::cross_process::quic) ip: std::net::IpAddr,
    pub(in crate::cross_process::quic) listener_port: Option<u16>,
    pub(in crate::cross_process::quic) admission_ref: Option<String>,
}

impl EndpointCapability {
    pub fn from_secret_bytes(
        secret_bytes: [u8; IROH_SECRET_KEY_BYTES],
        capability_ref: String,
    ) -> molten_node_host::error::Result<Self> {
        molten_preserves_shell::validate_content_ref(&capability_ref)?;
        Ok(Self {
            secret_key: iroh::SecretKey::from_bytes(&secret_bytes),
            capability_ref,
            unicast_bind: None,
        })
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    pub(crate) fn from_fixture_secret_bytes(secret_bytes: [u8; IROH_SECRET_KEY_BYTES], capability_ref: &str) -> Self {
        let canonical_ref = if molten_preserves_shell::validate_content_ref(capability_ref).is_ok() {
            capability_ref.to_owned()
        } else {
            format!("blake3:{}", blake3::hash(capability_ref.as_bytes()).to_hex())
        };
        Self {
            secret_key: iroh::SecretKey::from_bytes(&secret_bytes),
            capability_ref: canonical_ref,
            unicast_bind: None,
        }
    }

    pub fn capability_ref(&self) -> &str {
        &self.capability_ref
    }

    /// Extend this capability to one explicit, non-loopback unicast IP from an admitted cohort
    /// mapping (for example one ChaosControl guest's `eth0` address). Only the test-built guest
    /// constructs it; non-test code reaches a unicast bind only through a signed
    /// [`UnicastBindAdmission`]. Unspecified, multicast, 255.255.255.255, link-local and
    /// IPv4-mapped addresses deny, and a capability admits at most one such IP.
    // r[impl molten.testing.chaoscontrol_smr_profile]
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn with_unicast_bind(self, ip: std::net::IpAddr) -> molten_node_host::error::Result<Self> {
        self.extend_unicast(UnicastBind {
            ip,
            listener_port: None,
            admission_ref: None,
        })
    }

    pub(in crate::cross_process::quic) fn extend_unicast(
        mut self,
        bind: UnicastBind,
    ) -> molten_node_host::error::Result<Self> {
        if let Some(issue) = unicast_bind_issue(bind.ip) {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "unicast bind IP is not admitted: {issue}"
            )));
        }
        if self.unicast_bind.is_some() {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "endpoint capability already admits a unicast bind",
            ));
        }
        self.unicast_bind = Some(bind);
        Ok(self)
    }

    /// A listener binds explicit loopback, or this capability's admitted unicast IP on its fixed
    /// admitted port (any nonzero port for the test-built guest).
    /// Scoped or flow-labelled sockets never match, so neither is ever bound as a unicast address.
    pub fn permits_listener_bind(&self, address: std::net::SocketAddr) -> bool {
        let admitted = |bind: &UnicastBind| {
            bind.ip == address.ip()
                && address.port() != 0
                && bind.listener_port.is_none_or(|port| port == address.port())
        };
        address.ip().is_loopback() || (is_unscoped(address) && self.unicast_bind.as_ref().is_some_and(admitted))
    }

    /// A client binds explicit loopback, or this capability's admitted unicast IP on any port.
    pub fn permits_client_bind(&self, address: std::net::SocketAddr) -> bool {
        let admitted = |bind: &UnicastBind| bind.ip == address.ip();
        address.ip().is_loopback() || (is_unscoped(address) && self.unicast_bind.as_ref().is_some_and(admitted))
    }
}

/// Whether `address` carries no IPv6 scope id or flow label (`ip_hint_domain`).
pub(in crate::cross_process::quic) fn is_unscoped(address: std::net::SocketAddr) -> bool {
    crate::admit_ip_hint(&address).is_ok()
}

/// Why `ip` cannot be one explicit unicast bind, if it cannot.
pub(in crate::cross_process::quic) fn unicast_bind_issue(ip: std::net::IpAddr) -> Option<&'static str> {
    if ip.to_canonical() != ip {
        return Some("IPv4-mapped IPv6 address");
    }
    if ip.is_loopback() {
        return Some("loopback binds need no unicast bind admission");
    }
    if let std::net::IpAddr::V4(v4) = ip
        && (v4.is_broadcast() || v4.is_link_local())
    {
        return Some("IPv4 broadcast or link-local address");
    }
    crate::admit_ip_hint(&std::net::SocketAddr::new(ip, 1)).err().map(|issue| issue.as_str())
}

impl std::fmt::Debug for EndpointCapability {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IrohEndpointCapability")
            .field("capability_ref", &self.capability_ref)
            .field("secret_key", &"redacted")
            .field("unicast_bind", &self.unicast_bind)
            .finish()
    }
}

/// A remote endpoint the listener admits. The listener derives a session's observed peer context
/// from this entry for the actual authenticated remote `EndpointId`, never from its own
/// expectation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedPeer {
    /// Canonical public endpoint identity (`iroh:<EndpointId>`) the peer authenticates with.
    pub public_endpoint_identity: String,
    /// Peer context the peer was admitted under.
    pub peer_context_ref: String,
}

#[derive(Debug)]
pub struct ListenerInput {
    pub profile: Profile,
    pub protocol: ProtocolDescriptor,
    pub capability: EndpointCapability,
    pub bind_addr: std::net::SocketAddr,
    pub listener_identity_ref: String,
    pub expected_peer_context_ref: String,
    pub locator_cohort_ref: String,
    pub disclosure: EndpointDisclosurePolicy,
    pub validity: EndpointValidityCohort,
    pub admission: EndpointAdmissionState,
    pub observed_tick: u64,
    /// Remote endpoints admitted to open sessions, keyed by the caller's peer id. Any other
    /// authenticated endpoint is refused after its handshake.
    pub admitted_peers: std::collections::BTreeMap<String, AdmittedPeer>,
}

#[derive(Debug, Clone)]
pub struct ClientInput {
    pub profile: Profile,
    pub protocol: ProtocolDescriptor,
    pub capability: EndpointCapability,
    pub bind_addr: std::net::SocketAddr,
    pub endpoint: Endpoint,
    pub expected: ExpectedEndpointBinding,
    pub admission: EndpointAdmissionState,
    pub session_ref: String,
    pub request_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameEvidence {
    pub role: EndpointParticipantRole,
    pub descriptor_ref: String,
    pub session_ref: String,
    pub request_ref: String,
    pub payload_ref: String,
    pub acknowledgement_ref: String,
    pub remote_transport_identity_ref: String,
    pub payload_bytes: u64,
    pub delivery: DeliveryOutcome,
    pub retry: RetryDisposition,
    pub automatic_retry_count: u64,
    pub terminal_class: SessionTerminalClass,
    pub cleanup_evidence_ref: String,
}

pub struct ReceivedFrame {
    pub payload: Vec<u8>,
    pub evidence: FrameEvidence,
    /// Admitted peer id whose authenticated endpoint delivered the frame.
    pub peer_id: String,
}

impl std::fmt::Debug for ReceivedFrame {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CrossProcessReceivedFrame")
            .field("payload_ref", &self.evidence.payload_ref)
            .field("payload_bytes", &self.evidence.payload_bytes)
            .field("peer_id", &self.peer_id)
            .field("evidence", &self.evidence)
            .field("payload", &"redacted")
            .finish()
    }
}

/// One bounded listener poll. A rejected connection ends only that connection: the listener stays
/// ready and the caller keeps polling.
#[derive(Debug)]
#[octet::sealed_enum]
pub enum ListenerPoll {
    /// The accept deadline passed without an incoming connection.
    Idle,
    Received(ReceivedFrame),
    Rejected(ConnectionRejection),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionRejectionKind {
    /// The handshake failed or did not complete before the deadline.
    Handshake,
    /// The authenticated remote endpoint is not admitted, or its admitted peer context differs.
    UnadmittedPeer,
    /// An admitted session failed: stream, frame bound, payload derivation, or peer close.
    Session,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionRejection {
    pub kind: ConnectionRejectionKind,
    pub failure: molten_node_host::error::Failure,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenerCleanup {
    pub listener_identity_ref: String,
    pub descriptor_ref: String,
    pub generation: u64,
    pub drain_reason: ListenerDrainReason,
    pub terminal_class: ListenerTerminalClass,
    pub cleanup_evidence_ref: String,
}

pub struct Listener {
    pub(in crate::cross_process::quic) endpoint: iroh::Endpoint,
    pub(in crate::cross_process::quic) profile: Profile,
    pub(in crate::cross_process::quic) protocol: ProtocolDescriptor,
    pub(in crate::cross_process::quic) admission: EndpointAdmissionState,
    pub(in crate::cross_process::quic) endpoint_artifact: Endpoint,
    pub(in crate::cross_process::quic) endpoint_status: EndpointStatus,
    pub(in crate::cross_process::quic) state: CrossProcessListenerState,
    pub(in crate::cross_process::quic) admitted_peers: std::collections::BTreeMap<String, AdmittedPeer>,
    /// Set once a poll counts its session and cleared when that poll completes, so it stays set
    /// only while a poll is mid-session or after one was dropped there. It scopes
    /// `retire_abandoned_sessions` to that one session.
    pub(in crate::cross_process::quic) in_flight_session: bool,
    /// Test support: `accepted_sessions`, readable while a poll holds the listener.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub(in crate::cross_process::quic) accepted_sessions_probe: std::sync::Arc<std::sync::atomic::AtomicU64>,
    pub(in crate::cross_process::quic) bind: BindEvidence,
}

impl std::fmt::Debug for Listener {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IrohCrossProcessListener")
            .field("descriptor_ref", &self.endpoint_artifact.descriptor_ref)
            .field("listener_identity_ref", &self.state.identity.listener_identity_ref)
            .field("phase", &self.state.phase)
            .finish()
    }
}
