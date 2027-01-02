//! Live listener serve and loopback with bounded event scans.

use n0_future::StreamExt;

const LOOPBACK_LISTENER_MAX_EVENTS: u64 = 4;

const LOOPBACK_LISTENER_TIMEOUT_MS: u64 = 1_000;

/// Returns the canonical `iroh:<EndpointId>` of the node's unforgeable loopback sender keypair.
pub fn loopback_sender_endpoint_id(state_root: &std::path::Path) -> crate::failures::Result<String> {
    let root = crate::node_state::DirectoryRoot::open(state_root)?;
    super::endpoints::loopback_sender_endpoint_id_with_root(&root)
}

/// Bind the live listener, then serve it until its event bound or timeout.
pub async fn serve_control_live_listener(
    input: &super::super::vocabulary::requests::ControlLiveServeInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveServe> {
    super::super::listen::attach::bind_control_live_listener(input).await?.serve().await
}

pub async fn control_live_serve_listener_loopback(
    input: &super::super::vocabulary::requests::ControlLiveServeLoopbackInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveServeLoopback> {
    let state_root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    super::super::store::storage::validate_state_root(input.state_root)?;
    super::super::store::storage::ensure_state_layout(&state_root)?;
    let envelope = super::super::stamping::ingresses::control_live_ingress_envelope(&loopback_envelope_input(input))?;
    let LoopbackPair {
        ticket_ref,
        ticket_value,
        bound_endpoint_id,
        mut receiver_topic,
        sender,
        receiver_router,
        sender_router,
        node_id,
        endpoint_id,
    } = loopback_pair(&state_root, input.topic).await?;
    let published = super::super::online::publishing::publish_control_live_ingress(
        &super::super::vocabulary::requests::ControlLiveIngressPublishInput {
            sender: &sender,
            envelope_value: &envelope.value,
            node_id: input.from_peer,
            topology_profile_ref: None,
            transport_profile_ref: None,
            effective_max_attempts: None,
            effective_join_timeout_ms: None,
        },
    )
    .await?;
    let listener_input = super::super::vocabulary::requests::ControlLiveServeInput {
        state_root: input.state_root,
        topic: input.topic,
        max_events: LOOPBACK_LISTENER_MAX_EVENTS,
        event_timeout_ms: LOOPBACK_LISTENER_TIMEOUT_MS,
        max_requests_per_tick: input.max_requests_per_tick,
        supervisor_policy_value: None,
        bind_addr: None,
    };
    let mut listener = super::super::listen::endpoints::serve_node_control_live_listener_with_topic(
        &state_root,
        &listener_input,
        &mut receiver_topic,
        super::super::listen::endpoints::EndpointIdentityInput {
            node_id: &node_id,
            logical_endpoint_id: &endpoint_id,
            bound_endpoint_id: &bound_endpoint_id,
        },
    )
    .await?;
    listener.live_ticket_ref = Some(ticket_ref);
    listener.live_ticket_value = Some(ticket_value);
    receiver_router.shutdown().await.map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("live Iroh listener receiver shutdown failed: {error}"))
    })?;
    sender_router.shutdown().await.map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("live Iroh listener sender shutdown failed: {error}"))
    })?;
    debug_assert!(!envelope.envelope_ref.is_empty());
    debug_assert!(listener.live_ticket_ref.is_some());
    Ok(super::super::vocabulary::transits::ControlLiveServeLoopback {
        envelope_ref: envelope.envelope_ref,
        publish_receipt_ref: published.transport_receipt_ref,
        listener,
    })
}

fn loopback_envelope_input<'a>(
    input: &super::super::vocabulary::requests::ControlLiveServeLoopbackInput<'a>,
) -> super::super::vocabulary::requests::ControlIngressEnvelopeInput<'a> {
    super::super::vocabulary::requests::ControlIngressEnvelopeInput {
        request_value: input.request_value,
        from_peer: input.from_peer,
        to_node: input.to_node,
        topic: input.topic,
        sequence: input.sequence,
        peer_bootstrap_refs: input.peer_bootstrap_refs,
        authority_refs: input.authority_refs,
        policy_refs: input.policy_refs,
        resource_refs: input.resource_refs,
        evidence_refs: input.evidence_refs,
    }
}

struct LoopbackPair {
    ticket_ref: String,
    ticket_value: preserves::IOValue,
    bound_endpoint_id: String,
    receiver_topic: iroh_gossip::api::GossipTopic,
    sender: iroh_gossip::api::GossipSender,
    receiver_router: iroh::protocol::Router,
    sender_router: iroh::protocol::Router,
    node_id: String,
    endpoint_id: String,
}

async fn loopback_pair(
    state_root: &crate::node_state::DirectoryRoot,
    topic: &str,
) -> crate::failures::Result<LoopbackPair> {
    let identity = crate::credential::parse_identity(&super::super::store::storage::read_preserves(
        state_root,
        &crate::node_state::RelativePath::parse(super::super::vocabulary::settings::IDENTITY_FILE)?,
    )?)?;
    let lookup = iroh::address_lookup::memory::MemoryLookup::new();
    let receiver_endpoint = super::super::listen::endpoints::live_gossip_endpoint(
        &lookup,
        Some(super::super::listen::endpoints::stable_live_endpoint_secret(state_root, &identity)?),
        None,
    )
    .await?;
    let sender_endpoint = super::super::listen::endpoints::live_gossip_endpoint(
        &lookup,
        Some(super::super::listen::endpoints::loopback_sender_endpoint_secret(state_root, &identity)?),
        None,
    )
    .await?;
    let ticket = super::super::listen::endpoints::live_ticket_for_bound_endpoint(
        state_root,
        &identity,
        topic,
        &receiver_endpoint.addr(),
    )?;
    lookup.add_endpoint_info(receiver_endpoint.addr());
    lookup.add_endpoint_info(sender_endpoint.addr());
    let receiver_id = receiver_endpoint.id();
    let sender_id = sender_endpoint.id();
    let bound_endpoint_id = format!("iroh:{receiver_id}");
    let receiver_gossip = iroh_gossip::Gossip::builder().spawn(receiver_endpoint.clone());
    let sender_gossip = iroh_gossip::Gossip::builder().spawn(sender_endpoint.clone());
    let receiver_router = iroh::protocol::Router::builder(receiver_endpoint)
        .accept(iroh_gossip::ALPN, receiver_gossip.clone())
        .spawn();
    let sender_router = iroh::protocol::Router::builder(sender_endpoint)
        .accept(iroh_gossip::ALPN, sender_gossip.clone())
        .spawn();
    let topic_id = super::super::listen::endpoints::control_live_topic_id(topic);
    let receiver_topic = receiver_gossip.subscribe(topic_id, vec![sender_id]).await.map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("live Iroh listener receiver subscribe failed: {error}"))
    })?;
    let sender_topic = sender_gossip.subscribe_and_join(topic_id, vec![receiver_id]).await.map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("live Iroh listener sender join failed: {error}"))
    })?;
    let (sender, _unused_receiver) = sender_topic.split();
    debug_assert_ne!(receiver_id, sender_id);
    debug_assert!(bound_endpoint_id.starts_with("iroh:"));
    Ok(LoopbackPair {
        ticket_ref: ticket.ticket_ref,
        ticket_value: ticket.value,
        bound_endpoint_id,
        receiver_topic,
        sender,
        receiver_router,
        sender_router,
        node_id: identity.node_id.clone(),
        endpoint_id: identity.endpoint_id.clone(),
    })
}

pub(in super::super) struct EventScan {
    pub(in super::super) diagnostics: Vec<String>,
    pub(in super::super) transport_receipt_refs: Vec<String>,
    pub(in super::super) neighbor_events: Vec<String>,
    pub(in super::super) observed_events: u64,
}

pub(in super::super) async fn scan_events(
    state_root: &crate::node_state::DirectoryRoot,
    input: &super::super::vocabulary::requests::ControlLiveServeInput<'_>,
    receiver: &mut iroh_gossip::api::GossipTopic,
    node_id: &str,
) -> crate::failures::Result<EventScan> {
    let event_cap = usize::try_from(input.max_events).map_err(|_| {
        crate::failures::Failure::invalid_harness("node control live listener max events exceeds usize capacity")
    })?;
    let mut diagnostics = Vec::with_capacity(event_cap.saturating_add(2));
    let mut transport_receipt_refs = Vec::with_capacity(event_cap);
    let mut neighbor_events = Vec::with_capacity(event_cap);
    let mut observed_events = 0_u64;
    let mut dropped_unauthenticated = 0_u64;
    let max_dropped = super::super::vocabulary::settings::MAX_CONTROL_LIVE_LISTENER_EVENTS;
    let timeout = std::time::Duration::from_millis(input.event_timeout_ms);
    while observed_events < input.max_events && dropped_unauthenticated < max_dropped {
        let event = match tokio::time::timeout(timeout, receiver.next()).await {
            Ok(Some(Ok(event))) => event,
            Ok(Some(Err(error))) => {
                diagnostics.push(format!("live Iroh serve listener receive failed: {error}"));
                break;
            }
            Ok(None) => break,
            Err(_) => break,
        };
        match &event {
            iroh_gossip::api::Event::NeighborUp(endpoint) => {
                observed_events = observed_events.saturating_add(1);
                neighbor_events.push(format!("up:iroh:{endpoint}"));
            }
            iroh_gossip::api::Event::NeighborDown(endpoint) => {
                observed_events = observed_events.saturating_add(1);
                neighbor_events.push(format!("down:iroh:{endpoint}"));
            }
            iroh_gossip::api::Event::Lagged => {
                observed_events = observed_events.saturating_add(1);
                push_diagnostic(&mut diagnostics, "live Iroh serve listener lagged");
            }
            iroh_gossip::api::Event::Received(_) => {
                // Authenticate QUIC `delivered_from` + envelope in memory with ZERO disk writes.
                // Only authenticated, admitted deliveries push to `transport_receipt_refs` and
                // terminate the receive loop — spoofed/denied packets NEVER terminate `scan_events`.
                if let Some(received) = super::super::online::receiving::try_receive_admitted_live_ingress_event(
                    state_root,
                    &event,
                    super::super::online::receiving::LiveIngressTarget {
                        topic: input.topic,
                        receiver_node: node_id,
                    },
                )? {
                    observed_events = observed_events.saturating_add(1);
                    transport_receipt_refs.push(received.transport_receipt_ref);
                } else {
                    dropped_unauthenticated = dropped_unauthenticated.saturating_add(1);
                }
            }
            other => {
                let _ = other;
                observed_events = observed_events.saturating_add(1);
                push_diagnostic(&mut diagnostics, "live Iroh serve listener observed unrecognized gossip event");
            }
        }
        if !transport_receipt_refs.is_empty() {
            break;
        }
    }
    debug_assert!(observed_events <= input.max_events);
    debug_assert!(dropped_unauthenticated <= max_dropped);
    Ok(EventScan {
        diagnostics,
        transport_receipt_refs,
        neighbor_events,
        observed_events,
    })
}

fn push_diagnostic(diagnostics: &mut Vec<String>, message: &str) {
    diagnostics.push(message.to_string());
}
