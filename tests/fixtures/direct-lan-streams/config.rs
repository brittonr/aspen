use crate::*;

pub const FRAME_BYTES: u64 = 128;
pub const REQUEST: &[u8] = include_bytes!("request.bin");
pub const RESPONSE: &[u8] = include_bytes!("response.bin");
pub const PROFILE_ID: &str = "molten-iroh-direct-lan-stream-v1";
const SERVICE_ID: &str = "direct-stream-test-service";
const ALPN: &str = "molten/direct-protected-unix/v1";
const MIN_PROFILE_BUFFER_BYTES: u64 = 4096;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct RoleSpec {
    pub role: String,
    pub case: String,
    pub root: std::path::PathBuf,
    pub generation: u64,
    pub client_generation: u64,
    pub bind_ip: std::net::IpAddr,
    pub bind_port: u16,
    /// Two-host mode only: path, on the host running this role, of its own provisioned secret key.
    pub secret_path: Option<std::path::PathBuf>,
    /// Two-host mode only: both public EndpointIds, exchanged without either secret.
    pub identities: Option<Identities>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Identities {
    pub listener: String,
    pub client: String,
}

impl Identities {
    fn of(&self, is_client: bool) -> &str {
        if is_client { &self.client } else { &self.listener }
    }
}

pub fn bounds() -> molten::fabric_transport::DirectStreamBounds {
    molten::fabric_transport::DirectStreamBounds {
        max_connections: 1,
        max_frame_bytes: FRAME_BYTES,
        max_total_bytes: 4096,
        max_frames: 64,
        max_buffered_bytes: 6 * FRAME_BYTES + 1024,
        idle_timeout_ms: 750,
        total_timeout_ms: 5000,
        cleanup_timeout_ms: 5000,
    }
}

pub const SATURATION_BYTES: u64 = 4 * 1024 * 1024;

pub fn bounds_for(case: &str) -> molten::fabric_transport::DirectStreamBounds {
    if case != "queue-saturation" {
        return bounds();
    }
    molten::fabric_transport::DirectStreamBounds {
        max_connections: 1,
        max_frame_bytes: 32 * 1024,
        max_total_bytes: SATURATION_BYTES,
        max_frames: 4096,
        max_buffered_bytes: 6 * 32 * 1024 + 1024,
        idle_timeout_ms: 3000,
        total_timeout_ms: 16000,
        cleanup_timeout_ms: 5000,
    }
}

pub fn profile(case: &str) -> TestResult<molten::fabric_transport::Profile> {
    let frame_bytes = bounds_for(case).max_frame_bytes;
    debug_assert!(frame_bytes > 0);
    debug_assert!(MIN_PROFILE_BUFFER_BYTES >= FRAME_BYTES);
    Ok(molten::fabric_transport::profile(&molten::fabric_transport::TransportProfile {
        schema: molten::fabric_transport::TRANSPORT_PROFILE_SCHEMA.to_owned(),
        profile_id: PROFILE_ID.to_owned(),
        profile_ref: reference("direct-stream-test-profile")?,
        adapter_kind: molten::fabric_transport::TransportAdapterKind::IrohLive,
        capabilities: vec![molten::fabric_transport::TransportCapability::BidirectionalStreams],
        limits: molten::fabric_transport::TransportLimits {
            max_listeners: 1,
            max_sessions: 1,
            max_streams_per_session: 1,
            max_frame_bytes: frame_bytes,
            max_datagram_bytes: 1,
            max_queued_events: 64,
            max_queued_bytes: MIN_PROFILE_BUFFER_BYTES.max(frame_bytes),
            max_inflight_bytes: MIN_PROFILE_BUFFER_BYTES.max(frame_bytes),
            operation_deadline_ticks: 64,
        },
        non_claims: molten::fabric_transport::REQUIRED_TRANSPORT_NON_CLAIMS.to_vec(),
    })?)
}

pub fn protocol(generation: u64, case: &str) -> TestResult<molten::fabric_transport::ProtocolDescriptor> {
    Ok(molten::fabric_transport::ProtocolDescriptor {
        schema: molten::fabric_transport::TRANSPORT_PROTOCOL_SCHEMA.to_owned(),
        protocol_id: "protected-unix-consumer".to_owned(),
        version: "v1".to_owned(),
        alpn: ALPN.to_owned(),
        extension_id: "direct-stream-test-extension".to_owned(),
        service_id: SERVICE_ID.to_owned(),
        generation,
        max_listeners: 1,
        requested_capabilities: vec![molten::fabric_transport::TransportCapability::BidirectionalStreams],
        framing: molten::fabric_transport::FramingProfile {
            profile_id: "direct-stream-test-framing".to_owned(),
            profile_ref: reference("direct-stream-test-framing")?,
            max_frame_bytes: bounds_for(case).max_frame_bytes,
            length_prefix_bytes: 8,
            payload_hash_required: true,
        },
        cleanup_policy: molten::fabric_transport::ListenerCleanupPolicy::BoundedDrain { grace_ticks: 64 },
        registration_authority_ref: reference("direct-stream-registration-authority")?,
        profile_ref: profile(case)?.profile.profile_ref,
    })
}

mod endpoints {
    use super::*;

    pub fn identity(is_client: bool) -> String {
        iroh::SecretKey::from_bytes(&secret(is_client)).public().to_string()
    }

    pub fn secret(is_client: bool) -> [u8; 32] {
        [if is_client { 0x29 } else { 0x47 }; 32]
    }

    /// Reads an independently provisioned 32-byte secret that only its owning user can read.
    pub fn read_secret(path: &std::path::Path) -> TestResult<[u8; 32]> {
        let metadata = std::fs::symlink_metadata(path)?;
        if !metadata.is_file() || metadata.len() != 32 {
            return Err("provisioned secret must be a regular 32-byte file".into());
        }
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err("provisioned secret must not be group or world accessible".into());
        }
        Ok(<[u8; 32]>::try_from(std::fs::read(path)?.as_slice())?)
    }

    /// Same-host roles use the fixed fixture keys. Two-host roles read only their own host's
    /// secret and fail closed unless it derives the public identity the other host was given.
    pub fn secret_for(config: &RoleSpec, is_client: bool) -> TestResult<[u8; 32]> {
        let (path, identities) = match (&config.secret_path, &config.identities) {
            (None, None) => return Ok(secret(is_client)),
            (Some(path), Some(identities)) => (path, identities),
            _ => return Err("two-host role needs both its own secret and both public identities".into()),
        };
        let secret = read_secret(path)?;
        if iroh::SecretKey::from_bytes(&secret).public().to_string() != identities.of(is_client) {
            return Err("provisioned secret does not derive this role's exchanged public identity".into());
        }
        Ok(secret)
    }

    pub fn identity_for(config: &RoleSpec, is_client: bool) -> String {
        match &config.identities {
            Some(identities) => identities.of(is_client).to_owned(),
            None => identity(is_client),
        }
    }

    pub fn capability_for(
        config: &RoleSpec,
        is_client: bool,
    ) -> TestResult<molten::fabric_transport::EndpointCapability> {
        Ok(molten::fabric_transport::EndpointCapability::from_secret_bytes(
            secret_for(config, is_client)?,
            reference(if is_client {
                "direct-stream-client-capability"
            } else {
                "direct-stream-listener-capability"
            })?,
        )?)
    }

    pub fn request(generation: u64) -> molten::fabric::BoundaryResult<molten::fabric_transport::DirectStreamRequest> {
        Ok(molten::fabric_transport::DirectStreamRequest {
            request_ref: reference("protected-consumer-request")?,
            operation_ref: reference("protected-consumer-operation")?,
            resource_ref: reference("protected-consumer-resource")?,
            generation,
        })
    }

    pub fn peer(is_client: bool, generation: u64) -> TestResult<molten::fabric_transport::DirectPeerBinding> {
        peer_with(identity(!is_client), is_client, generation)
    }

    pub fn peer_for(
        config: &RoleSpec,
        is_client: bool,
        generation: u64,
    ) -> TestResult<molten::fabric_transport::DirectPeerBinding> {
        peer_with(identity_for(config, !is_client), is_client, generation)
    }

    fn peer_with(
        endpoint_id: String,
        is_client: bool,
        generation: u64,
    ) -> TestResult<molten::fabric_transport::DirectPeerBinding> {
        Ok(molten::fabric_transport::DirectPeerBinding {
            endpoint_id,
            peer_context_ref: reference("direct-stream-peer-context")?,
            service_id: SERVICE_ID.to_owned(),
            alpn: ALPN.to_owned(),
            generation,
            remote_role: if is_client {
                molten::fabric_transport::EndpointParticipantRole::Listener
            } else {
                molten::fabric_transport::EndpointParticipantRole::Client
            },
        })
    }

    pub fn listener_input(config: &RoleSpec) -> TestResult<molten::fabric_transport::ListenerInput> {
        Ok(molten::fabric_transport::ListenerInput {
            profile: profile(&config.case)?,
            protocol: protocol(config.generation, &config.case)?,
            capability: capability_for(config, false)?,
            bind_addr: std::net::SocketAddr::new(config.bind_ip, config.bind_port),
            listener_identity_ref: reference("direct-stream-listener")?,
            expected_peer_context_ref: reference("direct-stream-peer-context")?,
            locator_cohort_ref: reference("direct-stream-locator-cohort")?,
            disclosure: molten::fabric_transport::EndpointDisclosurePolicy {
                explicit_handoff_classes: vec![molten::fabric_transport::EndpointLocatorClass::Ip],
                default_readback_redacted: true,
            },
            validity: molten::fabric_transport::EndpointValidityCohort {
                cohort_ref: reference("direct-stream-validity")?,
                not_before_tick: 1,
                expires_at_tick: 100,
            },
            admission: molten::fabric_transport::EndpointAdmissionState::fully_active(),
            observed_tick: 10,
            admitted_peers: std::collections::BTreeMap::from([(
                "direct-stream-client".to_owned(),
                molten::fabric_transport::AdmittedPeer {
                    public_endpoint_identity: format!("iroh:{}", identity_for(config, true)),
                    peer_context_ref: reference("direct-stream-peer-context")?,
                },
            )]),
        })
    }

    pub fn client_input(
        config: &RoleSpec,
        endpoint: molten::fabric_transport::Endpoint,
    ) -> TestResult<molten::fabric_transport::ClientInput> {
        let d = &endpoint.descriptor;
        debug_assert!(!d.profile_id.is_empty());
        debug_assert!(!d.alpn.is_empty());
        Ok(molten::fabric_transport::ClientInput {
            profile: profile(&config.case)?,
            protocol: protocol(config.client_generation, &config.case)?,
            capability: capability_for(config, true)?,
            bind_addr: std::net::SocketAddr::new(config.bind_ip, 0),
            expected: molten::fabric_transport::ExpectedEndpointBinding {
                profile_id: d.profile_id.clone(),
                profile_ref: d.profile_ref.clone(),
                protocol_id: d.protocol_id.clone(),
                protocol_version: d.protocol_version.clone(),
                alpn: d.alpn.clone(),
                extension_id: d.extension_id.clone(),
                service_id: d.service_id.clone(),
                generation: d.generation,
                public_endpoint_identity: d.public_endpoint_identity.clone(),
                listener_identity_ref: d.listener_identity_ref.clone(),
                peer_context_ref: d.expected_peer_context_ref.clone(),
                observed_tick: 10,
            },
            endpoint,
            admission: molten::fabric_transport::EndpointAdmissionState::fully_active(),
            session_ref: reference("direct-stream-session")?,
            request_ref: reference("protected-consumer-request")?,
        })
    }
}
pub use self::endpoints::*;
