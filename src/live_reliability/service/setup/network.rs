pub struct Runtime {
    pub listener: crate::fabric_transport::Listener,
    pub port: crate::fabric_consistency::raft::ReplicaTransportPort,
    pub registration: crate::fabric_transport::IrohAdapter,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transport {
    pub profile: super::super::profiles::TransportProfileDto,
    pub protocol: super::super::profiles::ProtocolDescriptorDto,
    pub key_file: String,
    pub capability_ref: String,
    pub bind_addr: std::net::SocketAddr,
    pub client_bind_addr: std::net::SocketAddr,
    /// The signed admission of `bind_addr` as this node's one production unicast bind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unicast_bind: Option<crate::fabric_transport::UnicastBindAdmission>,
    pub listener_identity_ref: String,
    pub peer_context_ref: String,
    pub locator_cohort_ref: String,
    pub disclosure: super::super::profiles::EndpointDisclosurePolicyDto,
    pub validity: super::super::profiles::EndpointValidityCohortDto,
    pub admission: super::super::profiles::EndpointAdmissionStateDto,
    pub observed_tick: u64,
    pub local_descriptor_ref: String,
    pub peers: std::collections::BTreeMap<String, Peer>,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Peer {
    pub endpoint: Vec<u8>,
    pub expected: super::super::profiles::ExpectedEndpointBindingDto,
    pub session_ref: String,
    pub request_ref: String,
}

impl Transport {
    fn register_protocol(
        authority: &super::super::operator::access::Authorization,
        profile: &crate::fabric_transport::Profile,
        protocol: &crate::fabric_transport::ProtocolDescriptor,
        admission: &crate::fabric_transport::EndpointAdmissionState,
    ) -> crate::failures::Result<crate::fabric_transport::IrohAdapter> {
        let mut registration = crate::fabric_transport::IrohAdapter::new(profile.clone())?;
        crate::fabric_transport::TransportCommandShell::execute_command(
            &mut registration,
            &crate::fabric_transport::TransportCommand::Register {
                operation_id: authority.grant.grant_ref().to_string(),
                descriptor: protocol.clone(),
            },
        )
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("protocol registration failed: {error}")))?;
        let is_protocol_active = registration.state().protocols.values().any(|registered| {
            registered.descriptor == *protocol
                && registered.phase == crate::fabric_transport::ProtocolRegistrationPhase::Active
        });
        let is_capabilities_active = admission.registration_active
            && admission.transport_capability_active
            && admission.protocol_capability_active;
        let is_endpoint_ready = admission.profile_active && admission.listener_ready;
        if !is_protocol_active || !is_capabilities_active || !is_endpoint_ready {
            return Err(crate::failures::Failure::invalid_harness("protocol registration is not actively admitted"));
        }
        debug_assert!(is_protocol_active);
        debug_assert!(is_capabilities_active && is_endpoint_ready);
        Ok(registration)
    }

    fn peer_clients(
        &self,
        endpoints: std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
        profile: &crate::fabric_transport::Profile,
        protocol: &crate::fabric_transport::ProtocolDescriptor,
        capability: &crate::fabric_transport::EndpointCapability,
        admission: crate::fabric_transport::EndpointAdmissionState,
    ) -> crate::failures::Result<std::collections::BTreeMap<String, crate::fabric_transport::ClientInput>> {
        // `peer_endpoints` preserves the configured peer order, so each endpoint pairs with its peer.
        let peers = endpoints
            .into_iter()
            .zip(self.peers.values())
            .map(|((node, endpoint), peer)| {
                Ok((node, crate::fabric_transport::ClientInput {
                    profile: profile.clone(),
                    protocol: protocol.clone(),
                    capability: capability.clone(),
                    bind_addr: self.client_bind_addr,
                    endpoint,
                    expected: peer.expected.clone().into_binding()?,
                    admission,
                    session_ref: peer.session_ref.clone(),
                    request_ref: peer.request_ref.clone(),
                }))
            })
            .collect::<crate::failures::Result<std::collections::BTreeMap<_, _>>>()?;
        debug_assert_eq!(peers.len(), self.peers.len());
        debug_assert_ne!(self.client_bind_addr.port(), 0);
        Ok(peers)
    }

    pub async fn open(
        &self,
        authority: &super::super::operator::access::Authorization,
        protocol_ref: &str,
    ) -> crate::failures::Result<Runtime> {
        authority.require("serve")?;
        if self.peers.len() != 2 || !(1..=30_000).contains(&self.timeout_ms) {
            return Err(crate::failures::Failure::invalid_harness("transport requires exactly two bounded peers"));
        }
        let capability = self.capability(authority)?;
        let profile = self.profile.clone().into_profile()?;
        let protocol = self.protocol.clone().into_descriptor(&profile)?;
        let admission = self.admission.clone().into_state()?;
        let registration = Self::register_protocol(authority, &profile, &protocol, &admission)?;
        let endpoints = self.peer_endpoints()?;
        let listener = crate::fabric_transport::Listener::bind(crate::fabric_transport::ListenerInput {
            profile: profile.clone(),
            protocol: protocol.clone(),
            capability: capability.clone(),
            bind_addr: self.bind_addr,
            listener_identity_ref: self.listener_identity_ref.clone(),
            expected_peer_context_ref: self.peer_context_ref.clone(),
            locator_cohort_ref: self.locator_cohort_ref.clone(),
            disclosure: self.disclosure.clone().into_policy()?,
            validity: self.validity.clone().into_cohort()?,
            admission,
            observed_tick: self.observed_tick,
            admitted_peers: admitted_peers(&endpoints, &self.peer_context_ref),
        })
        .await?;
        if listener.handoff().descriptor_ref != self.local_descriptor_ref {
            return Err(crate::failures::Failure::invalid_harness(
                "live listener descriptor differs from signed configuration",
            ));
        }
        if listener.state().phase != crate::fabric_transport::CrossProcessListenerPhase::Ready {
            return Err(crate::failures::Failure::invalid_harness("bound transport listener is not ready"));
        }
        let peers = self.peer_clients(endpoints, &profile, &protocol, &capability, admission)?;
        let transport = crate::fabric_consistency::raft::ReplicaTransportPort::new(
            protocol_ref.to_string(),
            peers,
            std::time::Duration::from_millis(self.timeout_ms),
        )?;
        debug_assert_eq!(listener.handoff().descriptor_ref, self.local_descriptor_ref);
        debug_assert_eq!(listener.state().phase, crate::fabric_transport::CrossProcessListenerPhase::Ready);
        Ok(Runtime {
            listener,
            port: transport,
            registration,
        })
    }

    /// The configured voters a listener for this transport admits, keyed by node id.
    pub fn admitted_peers(
        &self,
    ) -> crate::failures::Result<std::collections::BTreeMap<String, crate::fabric_transport::AdmittedPeer>> {
        Ok(admitted_peers(&self.peer_endpoints()?, &self.peer_context_ref))
    }

    /// Each configured peer's signed endpoint descriptor, bounded before parsing.
    pub fn peer_endpoints(
        &self,
    ) -> crate::failures::Result<std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>> {
        self.peers
            .iter()
            .map(|(node, peer)| {
                if peer.endpoint.len() > 65_536 {
                    return Err(crate::failures::Failure::invalid_harness("peer endpoint frame bound"));
                }
                let value = crate::codec::parse_canonical_bytes(&peer.endpoint)?;
                Ok((node.clone(), crate::fabric_transport::cross_process::parse_endpoint(&value)?))
            })
            .collect()
    }

    fn capability(
        &self,
        authority: &super::super::operator::access::Authorization,
    ) -> crate::failures::Result<crate::fabric_transport::EndpointCapability> {
        let root = authority.root.secrets()?;
        let path = crate::node_state::RelativePath::parse(&self.key_file)?;
        if root.unix_mode(&path)?.is_none_or(|mode| mode & 0o777 != 0o600) {
            return Err(crate::failures::Failure::invalid_harness("transport key must be owner-only mode 0600"));
        }
        let bytes: [u8; 32] = serde_json::from_slice(&root.read(&path, 4096)?)
            .map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))?;
        let key = iroh::SecretKey::from_bytes(&bytes);
        let grant = authority.grant.grant();
        if key.public().to_string() == grant.probe_public_key
            || key.public().to_string() == grant.client_public_key
            || key.public().to_string() == authority.grant.operator_public_key()
        {
            return Err(crate::failures::Failure::invalid_harness(
                "transport key must be purpose-separated from probe and client",
            ));
        }
        let capability =
            crate::fabric_transport::EndpointCapability::from_secret_bytes(bytes, self.capability_ref.clone())?;
        debug_assert_ne!(key.public().to_string(), grant.probe_public_key);
        debug_assert_ne!(key.public().to_string(), grant.client_public_key);
        self.admitted(capability)
    }

    /// Extends `capability` by the signed unicast admission, which must name exactly the configured
    /// listener socket and share the client bind IP; without one the capability stays
    /// loopback-only.
    // r[impl molten.consensus.live_service_unicast_bind]
    pub(crate) fn admitted(
        &self,
        capability: crate::fabric_transport::EndpointCapability,
    ) -> crate::failures::Result<crate::fabric_transport::EndpointCapability> {
        let Some(admission) = &self.unicast_bind else {
            return Ok(capability);
        };
        if admission.bind_addr != self.bind_addr || admission.bind_addr.ip() != self.client_bind_addr.ip() {
            return Err(crate::failures::Failure::invalid_harness(
                "admitted unicast bind differs from the configured listener or client address",
            ));
        }
        capability.with_admitted_unicast_bind(admission)
    }
}

/// Peers dial with their listener transport key, so each configured voter is admitted under the
/// identity of its own signed endpoint descriptor, keyed by its node id, and under this node's own
/// listener peer context (each node's recipe may name a distinct context).
fn admitted_peers(
    endpoints: &std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
    local_peer_context_ref: &str,
) -> std::collections::BTreeMap<String, crate::fabric_transport::AdmittedPeer> {
    endpoints
        .iter()
        .map(|(node, endpoint)| {
            (node.clone(), crate::fabric_transport::AdmittedPeer::for_endpoint(endpoint, local_peer_context_ref))
        })
        .collect()
}
