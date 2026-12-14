use super::*;

// Explicit-address cohort helpers: listeners and clients whose keys and addresses come from an
// admitted cohort input instead of the deterministic test peers, plus their bind admission tests.

/// A listener bound at `bind_addr` with `capability`, admitting exactly `admitted_peers`.
pub async fn listener_bound(
    capability: EndpointCapability,
    bind_addr: std::net::SocketAddr,
    admitted_peers: std::collections::BTreeMap<String, AdmittedPeer>,
) -> molten_node_host::error::Result<Listener> {
    Listener::bind(ListenerInput {
        profile: test_profile(),
        protocol: protocol(),
        capability,
        bind_addr,
        listener_identity_ref: LISTENER_REF.to_string(),
        expected_peer_context_ref: PEER_CONTEXT_REF.to_string(),
        locator_cohort_ref: LOCATOR_COHORT_REF.to_string(),
        disclosure: disclosure(),
        validity: validity(),
        admission: EndpointAdmissionState::fully_active(),
        observed_tick: OBSERVED_TICK,
        admitted_peers,
    })
    .await
}

/// The handoff a [`listener_bound`] listener publishes for `public_endpoint_identity` at
/// `address`, derived without binding so every cohort member computes its peers' endpoints from
/// the same explicit input.
pub fn derived_endpoint(
    public_endpoint_identity: &str,
    address: std::net::SocketAddr,
) -> molten_node_host::error::Result<Endpoint> {
    let profile = test_profile();
    let protocol = protocol();
    let locator = iroh::TransportAddr::Ip(address);
    crate::cross_process::endpoint(&profile.profile, &protocol, &EndpointDescriptorBindings {
        public_endpoint_identity: public_endpoint_identity.to_string(),
        listener_identity_ref: LISTENER_REF.to_string(),
        expected_peer_context_ref: PEER_CONTEXT_REF.to_string(),
        locator_cohort_ref: LOCATOR_COHORT_REF.to_string(),
        locators: vec![EndpointLocator {
            class: EndpointLocatorClass::Ip,
            value: locator.to_string(),
        }],
        disclosure: disclosure(),
        resources: EndpointResourceBounds {
            max_sessions: profile.profile.limits.max_sessions,
            max_frame_bytes: protocol.framing.max_frame_bytes,
            max_queued_bytes: profile.profile.limits.max_queued_bytes,
            max_inflight_bytes: profile.profile.limits.max_inflight_bytes,
        },
        validity: validity(),
    })
}

/// A client input that dials `endpoint` with `capability` from `bind_addr`.
pub fn client_input_with(
    endpoint: Endpoint,
    capability: EndpointCapability,
    bind_addr: std::net::SocketAddr,
) -> ClientInput {
    ClientInput {
        profile: test_profile(),
        protocol: protocol(),
        capability,
        bind_addr,
        expected: expected(&endpoint),
        endpoint,
        admission: EndpointAdmissionState::fully_active(),
        session_ref: SESSION_REF.to_string(),
        request_ref: REQUEST_REF.to_string(),
    }
}

/// The admitted-peer entry for a remote endpoint that dials with `capability`.
pub fn admitted_peer_with(capability: &EndpointCapability) -> AdmittedPeer {
    AdmittedPeer {
        public_endpoint_identity: capability.public_endpoint_identity(),
        peer_context_ref: PEER_CONTEXT_REF.to_string(),
    }
}

#[cfg(test)]
pub(super) fn unicast(ip: [u8; 4], port: u16) -> std::net::SocketAddr {
    std::net::SocketAddr::from((ip, port))
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[cfg(test)]
#[test]
pub(super) fn default_capability_stays_loopback_only() {
    let capability = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF);
    assert!(capability.permits_listener_bind(unicast([127, 0, 0, 1], 0)));
    assert!(capability.permits_client_bind(unicast([127, 0, 0, 1], 0)));
    assert!(!capability.permits_listener_bind(unicast([10, 0, 0, 2], 7_400)));
    assert!(!capability.permits_client_bind(unicast([10, 0, 0, 2], 0)));
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[cfg(test)]
#[test]
pub(super) fn unicast_capability_admits_only_its_own_ip_and_fixed_listener_port() {
    let capability = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF)
        .with_unicast_bind(std::net::IpAddr::from([10, 0, 0, 2]))
        .expect("admitted unicast bind");
    assert!(capability.permits_listener_bind(unicast([10, 0, 0, 2], 7_400)));
    assert!(capability.permits_client_bind(unicast([10, 0, 0, 2], 0)));
    assert!(!capability.permits_listener_bind(unicast([10, 0, 0, 2], 0)));
    assert!(!capability.permits_listener_bind(unicast([10, 0, 0, 3], 7_400)));
    assert!(!capability.permits_client_bind(unicast([10, 0, 0, 3], 0)));
    let twice = capability.with_unicast_bind(std::net::IpAddr::from([10, 0, 0, 3]));
    assert!(twice.is_err(), "a capability admits at most one unicast IP");
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[cfg(test)]
#[test]
pub(super) fn unicast_bind_admission_denies_ambient_and_scoped_addresses() {
    for ip in [
        std::net::IpAddr::from([0, 0, 0, 0]),
        std::net::IpAddr::from([127, 0, 0, 1]),
        std::net::IpAddr::from([224, 0, 0, 1]),
        std::net::IpAddr::from([255, 255, 255, 255]),
        std::net::IpAddr::from([169, 254, 1, 1]),
        std::net::IpAddr::from(std::net::Ipv6Addr::UNSPECIFIED),
        std::net::IpAddr::from(std::net::Ipv6Addr::LOCALHOST),
        std::net::IpAddr::from(std::net::Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1)),
        std::net::IpAddr::from(std::net::Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 1)),
        std::net::IpAddr::from(std::net::Ipv4Addr::UNSPECIFIED.to_ipv6_mapped()),
        std::net::IpAddr::from(std::net::Ipv4Addr::LOCALHOST.to_ipv6_mapped()),
        std::net::IpAddr::from(std::net::Ipv4Addr::new(10, 0, 0, 2).to_ipv6_mapped()),
    ] {
        let admitted = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF).with_unicast_bind(ip);
        assert!(admitted.is_err(), "{ip} must not become a unicast bind");
    }
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[cfg(test)]
#[tokio::test]
pub(super) async fn unadmitted_unicast_listener_and_client_deny_before_binding() {
    let capability = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF);
    let peers = std::collections::BTreeMap::from([("node-b".to_string(), admitted_peer_with(&capability))]);
    let denied = listener_bound(capability.clone(), unicast([10, 0, 0, 2], 7_400), peers).await;
    let error = denied.expect_err("unadmitted unicast listener").to_string();
    assert!(error.contains("admitted unicast bind"), "{error}");
    let client = ClientEndpoint::new(unicast([10, 0, 0, 2], 0), capability);
    assert!(client.expect_err("unadmitted unicast client").to_string().contains("admitted unicast bind"));
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[cfg(test)]
#[tokio::test]
pub(super) async fn unicast_capability_denies_a_different_unicast_ip_at_bind() {
    let capability = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF)
        .with_unicast_bind(std::net::IpAddr::from([10, 0, 0, 2]))
        .expect("admitted unicast bind");
    let denied = listener_bound(capability.clone(), unicast([10, 0, 0, 3], 7_400), Default::default()).await;
    let error = denied.expect_err("mismatched unicast listener").to_string();
    assert!(error.contains("admitted unicast bind"), "{error}");
    let client = ClientEndpoint::new(unicast([10, 0, 0, 3], 0), capability);
    assert!(client.expect_err("mismatched unicast client").to_string().contains("admitted unicast bind"));
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[cfg(test)]
#[test]
pub(super) fn client_endpoint_recognizes_only_inputs_bound_to_its_address_and_capability() {
    let capability = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF);
    let (address, _claim) = fixed_client_addr();
    let client = ClientEndpoint::new(address, capability.clone()).expect("client endpoint");
    let endpoint = derived_endpoint(&capability.public_endpoint_identity(), unicast([127, 0, 0, 1], 7_400))
        .expect("derived endpoint");
    assert!(client.is_bound_input(&client_input_with(endpoint.clone(), capability.clone(), address)));
    let elsewhere = unicast([127, 0, 0, 1], address.port().wrapping_add(1).max(1));
    assert!(!client.is_bound_input(&client_input_with(endpoint.clone(), capability, elsewhere)));
    let other = self::capability(CLIENT_SECRET_BYTE, CLIENT_CAPABILITY_REF);
    assert!(!client.is_bound_input(&client_input_with(endpoint, other, address)));
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[cfg(test)]
#[tokio::test]
pub(super) async fn derived_endpoint_matches_the_bound_listener_handoff() {
    let capability = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF);
    let (address, _claim) = fixed_client_addr();
    let listener = listener_bound(capability.clone(), address, Default::default())
        .await
        .expect("explicit-address listener");
    let derived = derived_endpoint(&capability.public_endpoint_identity(), address).expect("derived endpoint");
    assert_eq!(listener.handoff(), &derived);
    let elsewhere = std::net::SocketAddr::from(([127, 0, 0, 1], address.port().wrapping_add(1).max(1)));
    let moved = derived_endpoint(&capability.public_endpoint_identity(), elsewhere).expect("moved endpoint");
    assert_ne!(listener.handoff().descriptor_ref, moved.descriptor_ref);
}

#[cfg(test)]
pub(super) fn admission_at(address: std::net::SocketAddr) -> UnicastBindAdmission {
    UnicastBindAdmission {
        bind_addr: address,
        admission_ref: LOCATOR_COHORT_REF.to_string(),
    }
}

#[cfg(test)]
pub(super) fn admitted(
    byte: u8,
    capability_ref: &str,
    address: std::net::SocketAddr,
) -> molten_node_host::error::Result<EndpointCapability> {
    capability(byte, capability_ref).with_admitted_unicast_bind(&admission_at(address))
}

/// This host's routed non-loopback IPv4 source address, discovered without sending a packet.
#[cfg(test)]
pub(super) fn routed_unicast_ip() -> Option<std::net::IpAddr> {
    let socket = std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((std::net::Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    let is_exportable = crate::admit_ip_hint(&std::net::SocketAddr::new(ip, 1)).is_ok();
    (!ip.is_loopback() && is_exportable).then_some(ip)
}

// Deterministic on every host: no socket binds, so the admitted address need not exist locally.
// r[verify molten.fabric_transport.live_service_unicast_bind]
#[cfg(test)]
#[test]
pub(super) fn admitted_unicast_bind_permits_exactly_its_socket_and_records_its_admission() {
    let address = unicast([192, 0, 2, 10], 7_400);
    let capability = admitted(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF, address).expect("admitted");
    assert!(capability.permits_listener_bind(address));
    assert!(capability.permits_client_bind(unicast([192, 0, 2, 10], 0)));
    assert!(capability.permits_listener_bind(unicast([127, 0, 0, 1], 7_400)), "loopback stays admitted");
    let listener = capability.bind_evidence(address);
    assert_eq!(listener.class, BindClass::AdmittedUnicast);
    assert_eq!(listener.admission_ref.as_deref(), Some(LOCATOR_COHORT_REF));
    let client = ClientEndpoint::new(unicast([192, 0, 2, 10], 0), capability).expect("unbound client");
    assert_eq!(client.bind_evidence().class, BindClass::AdmittedUnicast);
    assert_eq!(client.bind_evidence().admission_ref.as_deref(), Some(LOCATOR_COHORT_REF));
}

// Binding a non-loopback IP needs that IP on a local interface. The Nix nextest sandbox has only
// loopback, so this runs explicitly (`--ignored`) on a host with a routed IPv4 address and fails
// when there is none. The deterministic admission test above runs everywhere.
// r[verify molten.fabric_transport.live_service_unicast_bind]
#[cfg(test)]
#[tokio::test]
#[ignore = "binds a routed non-loopback IPv4 address; the build sandbox has only loopback"]
pub(super) async fn admitted_unicast_bind_binds_serves_and_records_its_admission() {
    let ip = routed_unicast_ip().expect("a routed non-loopback IPv4 address on this host");
    let port = std::net::UdpSocket::bind((ip, 0)).and_then(|socket| socket.local_addr()).expect("free port").port();
    let address = std::net::SocketAddr::new(ip, port);
    let listener_capability = admitted(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF, address).expect("admitted");
    let client_capability = admitted(CLIENT_SECRET_BYTE, CLIENT_CAPABILITY_REF, address).expect("admitted client");
    let peers = std::collections::BTreeMap::from([("client".to_string(), admitted_peer_with(&client_capability))]);
    let mut listener = listener_bound(listener_capability, address, peers).await.expect("admitted unicast listener");
    assert_eq!(listener.bind_evidence().class, BindClass::AdmittedUnicast);
    assert_eq!(listener.bind_evidence().admission_ref.as_deref(), Some(LOCATOR_COHORT_REF));
    let client = ClientEndpoint::new(std::net::SocketAddr::new(ip, 0), client_capability.clone()).expect("client");
    assert_eq!(client.bind_evidence().class, BindClass::AdmittedUnicast);
    let input = client_input_with(listener.handoff().clone(), client_capability, client.bind_addr());
    let (sent, received) = tokio::join!(
        client.exchange_frame(input, PAYLOAD, live_timeout()),
        listener.accept_one_frame(SESSION_REF, REQUEST_REF, live_timeout())
    );
    assert_eq!(received.expect("unicast listener receives").payload, PAYLOAD);
    sent.expect("unicast exchange");
}

// r[verify molten.fabric_transport.live_service_unicast_bind]
#[cfg(test)]
#[tokio::test]
pub(super) async fn unicast_admission_denies_every_unadmitted_bind_before_binding() {
    let address = unicast([10, 0, 0, 2], 7_400);
    let capability = admitted(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF, address).expect("admitted");
    assert_eq!(capability.bind_evidence(unicast([127, 0, 0, 1], 7_400)).class, BindClass::Loopback);
    for unadmitted in [unicast([10, 0, 0, 3], 7_400), unicast([10, 0, 0, 2], 7_401)] {
        let denied = listener_bound(capability.clone(), unadmitted, Default::default()).await;
        assert!(denied.expect_err("unadmitted listener bind").to_string().contains("admitted unicast bind"));
    }
    let default = self::capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF);
    let denied = listener_bound(default, address, Default::default()).await;
    assert!(denied.expect_err("default capability").to_string().contains("admitted unicast bind"));
    for ambient in [
        unicast([0, 0, 0, 0], 7_400),
        unicast([169, 254, 1, 1], 7_400),
        unicast([224, 0, 0, 1], 7_400),
        std::net::SocketAddr::new(std::net::Ipv4Addr::new(10, 0, 0, 2).to_ipv6_mapped().into(), 7_400),
        // IPv6 link-local.
        std::net::SocketAddr::new(std::net::Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1).into(), 7_400),
        // Scoped global IPv6: the scope id itself denies.
        "[2001:db8::7%2]:7400".parse().unwrap(),
        unicast([10, 0, 0, 2], 0),
    ] {
        assert!(admitted(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF, ambient).is_err(), "{ambient} admitted");
    }
    let second = capability.with_admitted_unicast_bind(&admission_at(unicast([10, 0, 0, 3], 7_400)));
    assert!(second.is_err(), "a capability admits at most one unicast IP");
    let global: std::net::SocketAddr = "[2001:db8::7]:7400".parse().unwrap();
    let unscoped = admitted(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF, global).expect("unscoped global");
    assert!(!unscoped.permits_listener_bind("[2001:db8::7%2]:7400".parse().unwrap()), "scoped listener bind");
    assert!(!unscoped.permits_client_bind("[2001:db8::7%2]:0".parse().unwrap()), "scoped client bind");
    let mut unreferenced = admission_at(address);
    unreferenced.admission_ref = "not-a-reference".into();
    let unreferenced =
        self::capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF).with_admitted_unicast_bind(&unreferenced);
    assert!(unreferenced.is_err());
}
