#[cfg(test)]
mod tests;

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
    debug_assert!(!public_endpoint_identity.is_empty());
    debug_assert!(protocol.framing.max_frame_bytes > 0);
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
