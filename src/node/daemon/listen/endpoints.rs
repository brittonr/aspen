//! Stable live endpoint identity, tickets for bound endpoints, and gossip setup.

pub(in super::super) struct EndpointIdentityInput<'a> {
    pub(in super::super) node_id: &'a str,
    pub(in super::super) logical_endpoint_id: &'a str,
    pub(in super::super) bound_endpoint_id: &'a str,
}

pub(in super::super) async fn serve_node_control_live_listener_with_topic(
    state_root: &crate::node_state::DirectoryRoot,
    input: &super::super::vocabulary::requests::ControlLiveServeInput<'_>,
    receiver: &mut iroh_gossip::api::GossipTopic,
    endpoint: EndpointIdentityInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveServe> {
    let EndpointIdentityInput {
        node_id,
        logical_endpoint_id,
        bound_endpoint_id,
    } = endpoint;
    super::super::records::guards::validate_listener_event_limit(input.max_events)?;
    super::super::records::guards::validate_loop_request_limit(input.max_requests_per_tick)?;
    let startup = super::super::store::leases::current_startup_receipt(state_root)?;
    let mut scan = super::super::listen::listening::scan_events(state_root, input, receiver, node_id).await?;
    let service_input = super::super::vocabulary::requests::ControlServeInput {
        state_root: input.state_root,
        topic: input.topic,
        // One drain tick never waits, so the interval only binds the receipt.
        max_ticks: 1,
        tick_interval_ms: super::super::vocabulary::settings::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        max_requests_per_tick: input.max_requests_per_tick,
        supervisor_policy_value: input.supervisor_policy_value,
        stop_marker: None,
    };
    let service = super::super::ops::serving::serve_control_with_root(
        state_root,
        &service_input,
        &super::super::ops::pacing::LiveServiceWait::open()?,
    )?;
    if service.decision != "pass" {
        scan.diagnostics
            .push(format!("node control live listener service drain decision {}", service.decision));
    }
    let decision = if scan.diagnostics.is_empty() { "pass" } else { "deny" };
    let receipt_value = super::super::encoding::transports::live_listener_receipt_value(
        &super::super::encoding::transports::ListenerReceiptValueInput {
            decision,
            startup_receipt_ref: &startup.receipt_ref,
            node_id,
            logical_endpoint_id,
            bound_endpoint_id,
            topic: input.topic,
            max_events: input.max_events,
            observed_events: scan.observed_events,
            transport_receipt_refs: &scan.transport_receipt_refs,
            neighbor_events: &scan.neighbor_events,
            service_receipt_ref: &service.service_receipt_ref,
            diagnostics: &scan.diagnostics,
        },
    )?;
    let listener_receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    super::super::store::storage::write_preserves(
        state_root,
        &super::super::store::paths::control_live_listener_receipt_path(&listener_receipt_ref)?,
        &receipt_value,
    )?;
    super::super::store::storage::import_artifact(state_root, &receipt_value)?;
    debug_assert!(!listener_receipt_ref.is_empty());
    debug_assert_eq!(decision == "pass", scan.diagnostics.is_empty());
    Ok(super::super::vocabulary::transits::ControlLiveServe {
        listener_receipt_ref,
        listener_receipt_value: receipt_value,
        service,
        transport_receipt_refs: scan.transport_receipt_refs,
        neighbor_events: scan.neighbor_events,
        observed_events: scan.observed_events,
        bound_endpoint_id: bound_endpoint_id.to_string(),
        live_ticket_ref: None,
        live_ticket_value: None,
    })
}

pub(in super::super) fn stable_live_endpoint_secret(
    state_root: &crate::node_state::DirectoryRoot,
    identity: &crate::credential::Identity,
) -> crate::failures::Result<iroh::SecretKey> {
    let identity_namespace = state_root.identity()?;
    crate::fabric_crypto_identity::load_transport_secret_for(
        &identity_namespace,
        crate::fabric_crypto_identity::TransportSecretLookup {
            expected_endpoint_id: &identity.endpoint_id,
            expected_handle_ref: &identity.secret_ref,
            backend_ref: &identity.backend_ref,
        },
    )
}

pub(in super::super) fn stable_live_endpoint_id(identity: &crate::credential::Identity) -> String {
    identity.endpoint_id.clone()
}

/// Strictly validates a canonical `iroh:<EndpointId>` transport identity string.
pub(in super::super) fn validate_iroh_endpoint_id(raw: &str) -> crate::failures::Result<iroh::EndpointId> {
    let encoded = raw.strip_prefix("iroh:").ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!(
            "live Iroh transport endpoint identity `{raw}` must start with `iroh:`"
        ))
    })?;
    let parsed = encoded.parse::<iroh::EndpointId>().map_err(|error| {
        crate::failures::Failure::invalid_harness(format!(
            "live Iroh transport endpoint identity `{raw}` is not a valid iroh::EndpointId: {error}"
        ))
    })?;
    if format!("iroh:{parsed}") != raw {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "live Iroh transport endpoint identity `{raw}` is not in canonical format"
        )));
    }
    Ok(parsed)
}

/// Derives a deterministic, unforgeable loopback sender secret from the node's own private
/// transport secret so single-root loopback harnesses authenticate with a pinned `EndpointId`
/// distinct from the receiver's `EndpointId`.
pub(in super::super) fn loopback_sender_endpoint_secret(
    state_root: &crate::node_state::DirectoryRoot,
    identity: &crate::credential::Identity,
) -> crate::failures::Result<iroh::SecretKey> {
    let base_secret = stable_live_endpoint_secret(state_root, identity)?;
    let derived = blake3::keyed_hash(&base_secret.to_bytes(), b"molten.node-control.live.loopback-sender.v1");
    Ok(iroh::SecretKey::from_bytes(derived.as_bytes()))
}

/// Returns the canonical `iroh:<EndpointId>` of the node's unforgeable loopback sender keypair
/// using an already-opened node-state capability root.
pub(in super::super) fn loopback_sender_endpoint_id_with_root(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<String> {
    let identity = crate::credential::parse_identity(&super::super::store::storage::read_preserves(
        root,
        &crate::node_state::RelativePath::parse(super::super::vocabulary::settings::IDENTITY_FILE)?,
    )?)?;
    let secret = loopback_sender_endpoint_secret(root, &identity)?;
    Ok(format!("iroh:{}", secret.public()))
}

/// Only exchanged-hint-domain IP addresses are exported; relay addresses pass through.
fn live_ticket_address_refs(addr: &iroh::EndpointAddr) -> Vec<String> {
    addr.addrs
        .iter()
        .filter(|address| crate::fabric_transport::is_exportable_hint(address))
        .map(ToString::to_string)
        .collect()
}

pub(in super::super) fn live_ticket_for_bound_endpoint(
    state_root: &crate::node_state::DirectoryRoot,
    identity: &crate::credential::Identity,
    topic: &str,
    addr: &iroh::EndpointAddr,
) -> crate::failures::Result<super::super::access::entitlements::ControlLiveTicket> {
    let address_refs = live_ticket_address_refs(addr);
    let value = super::super::access::issuance::control_live_ticket_value(
        &super::super::vocabulary::offers::ControlLiveTicketInput {
            node_id: &identity.node_id,
            identity_ref: &identity.identity_ref,
            logical_endpoint_id: &identity.endpoint_id,
            live_endpoint_id: &format!("iroh:{}", addr.id),
            topic,
            address_refs: &address_refs,
            policy_refs: &identity.policy_refs,
            evidence_refs: &identity.receipt_refs,
        },
    )?;
    let ticket = super::super::access::issuance::parse_control_live_ticket(&value)?;
    super::super::store::storage::import_artifact(state_root, &value)?;
    Ok(ticket)
}

/// Binds the live gossip endpoint. Without `bind_addr` it stays on `127.0.0.1` with an ephemeral
/// port; an explicit address follows the direct-endpoint convention (one explicit unicast
/// address, relays disabled) and must also name a fixed port, so the ticket advertises exactly it.
pub(in super::super) async fn live_gossip_endpoint(
    lookup: &iroh::address_lookup::memory::MemoryLookup,
    secret_key: Option<iroh::SecretKey>,
    bind_addr: Option<std::net::SocketAddr>,
) -> crate::failures::Result<iroh::Endpoint> {
    let bind_addr = match bind_addr {
        Some(address) => validate_live_bind_address(address)?,
        None => std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0)),
    };
    let mut builder = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .address_lookup(lookup.clone())
        .alpns(vec![iroh_gossip::ALPN.to_vec()])
        .clear_ip_transports()
        .bind_addr(bind_addr)
        .map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("live Iroh endpoint bind addr failed: {error}"))
        })?;
    if let Some(secret_key) = secret_key {
        builder = builder.secret_key(secret_key);
    }
    debug_assert!(!bind_addr.ip().is_unspecified());
    debug_assert!(!bind_addr.ip().is_multicast());
    builder
        .bind()
        .await
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("live Iroh endpoint bind failed: {error}")))
}

// r[impl molten.evidence_gates.flake_checks_canonical_non_circular]
/// Accepts only one explicit unicast address with a fixed port: the unspecified (`0.0.0.0`, `::`)
/// and multicast addresses the direct profile refuses, and port 0, which the reliability recipe
/// refuses, are denied.
pub fn validate_live_bind_address(address: std::net::SocketAddr) -> crate::failures::Result<std::net::SocketAddr> {
    if address.ip().is_unspecified() || address.ip().is_multicast() || address.port() == 0 {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "live Iroh bind address {address} must be one explicit unicast address with a fixed port"
        )));
    }
    Ok(address)
}

/// Parses and validates a `--live-bind` value.
pub fn parse_live_bind_address(text: &str) -> crate::failures::Result<std::net::SocketAddr> {
    let address = text.parse::<std::net::SocketAddr>().map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("live Iroh bind address {text:?} is malformed: {error}"))
    })?;
    validate_live_bind_address(address)
}

pub(in super::super) fn control_live_topic_id(topic: &str) -> iroh_gossip::TopicId {
    let digest = blake3::hash(format!("molten.node-control.live.topic.v1:{topic}").as_bytes());
    iroh_gossip::TopicId::from_bytes(*digest.as_bytes())
}
