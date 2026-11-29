// Explicit-address cohort helpers: listeners and clients whose keys and addresses come from an
// admitted cohort input instead of the deterministic test peers, plus their bind admission tests.

/// A listener bound at `bind_addr` with `capability`, admitting exactly `admitted_peers`.
pub(crate) async fn listener_bound(
    capability: EndpointCapability,
    bind_addr: std::net::SocketAddr,
    admitted_peers: std::collections::BTreeMap<String, AdmittedPeer>,
) -> crate::error::Result<Listener> {
    Listener::bind(ListenerInput {
        profile: profile(),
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
pub(crate) fn derived_endpoint(
    public_endpoint_identity: &str,
    address: std::net::SocketAddr,
) -> crate::error::Result<Endpoint> {
    let profile = profile();
    let protocol = protocol();
    let locator = iroh::TransportAddr::Ip(address);
    crate::fabric_transport::cross_process::endpoint(&profile.profile, &protocol, &EndpointDescriptorBindings {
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
pub(crate) fn client_input_with(
    endpoint: Endpoint,
    capability: EndpointCapability,
    bind_addr: std::net::SocketAddr,
) -> ClientInput {
    ClientInput {
        profile: profile(),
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
pub(crate) fn admitted_peer_with(capability: &EndpointCapability) -> AdmittedPeer {
    AdmittedPeer {
        public_endpoint_identity: capability.public_endpoint_identity(),
        peer_context_ref: PEER_CONTEXT_REF.to_string(),
    }
}

fn unicast(ip: [u8; 4], port: u16) -> std::net::SocketAddr {
    std::net::SocketAddr::from((ip, port))
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn default_capability_stays_loopback_only() {
    let capability = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF);
    assert!(capability.permits_listener_bind(unicast([127, 0, 0, 1], 0)));
    assert!(capability.permits_client_bind(unicast([127, 0, 0, 1], 0)));
    assert!(!capability.permits_listener_bind(unicast([10, 0, 0, 2], 7_400)));
    assert!(!capability.permits_client_bind(unicast([10, 0, 0, 2], 0)));
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn unicast_capability_admits_only_its_own_ip_and_fixed_listener_port() {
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
#[test]
fn unicast_bind_admission_denies_ambient_and_scoped_addresses() {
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
#[tokio::test]
async fn unadmitted_unicast_listener_and_client_deny_before_binding() {
    let capability = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF);
    let peers = std::collections::BTreeMap::from([("node-b".to_string(), admitted_peer_with(&capability))]);
    let denied = listener_bound(capability.clone(), unicast([10, 0, 0, 2], 7_400), peers).await;
    let error = denied.expect_err("unadmitted unicast listener").to_string();
    assert!(error.contains("admitted unicast bind"), "{error}");
    let client = ClientEndpoint::new(unicast([10, 0, 0, 2], 0), capability);
    assert!(client.expect_err("unadmitted unicast client").to_string().contains("admitted unicast bind"));
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[tokio::test]
async fn unicast_capability_denies_a_different_unicast_ip_at_bind() {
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
#[test]
fn client_endpoint_recognizes_only_inputs_bound_to_its_address_and_capability() {
    let capability = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF);
    let address = fixed_client_addr();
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
#[tokio::test]
async fn derived_endpoint_matches_the_bound_listener_handoff() {
    let capability = capability(LISTENER_SECRET_BYTE, LISTENER_CAPABILITY_REF);
    let address = fixed_client_addr();
    let listener =
        listener_bound(capability.clone(), address, Default::default()).await.expect("explicit-address listener");
    let derived = derived_endpoint(&capability.public_endpoint_identity(), address).expect("derived endpoint");
    assert_eq!(listener.handoff(), &derived);
    let elsewhere = std::net::SocketAddr::from(([127, 0, 0, 1], address.port().wrapping_add(1).max(1)));
    let moved = derived_endpoint(&capability.public_endpoint_identity(), elsewhere).expect("moved endpoint");
    assert_ne!(listener.handoff().descriptor_ref, moved.descriptor_ref);
}
