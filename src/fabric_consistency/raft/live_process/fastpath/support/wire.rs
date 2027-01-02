//! One child's fast-path wire over the fast-path ALPN on loopback. Outbound frames go through one
//! ordered queue per peer, each drained by its own task over the shared authenticated transport,
//! so a crashed peer's transport timeouts never stall the replica's turns or another peer's frames
//! and every peer receives this node's frames in send order. Inbound frames come through the
//! authenticated, budgeted ingress pump. Fault injection lives here too: isolation drops inbound
//! frames, a swap reorders the next two `Accept` frames to one peer, and every `Accept` sent in a
//! term is kept for a later stale replay.

use super::super::*;

type Frame = crate::fabric_consistency::fastpath::shell::FastPathFrame;
type Pump = crate::fabric_consistency::raft::ReplicaIngressPump<crate::fabric_consistency::raft::FastPathFrameSource>;
type Endpoints = std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>;
type Counter = std::sync::atomic::AtomicU64;

/// The fast-path listener keys of the five voters, distinct from every base listener key.
const FAST_SECRET_BYTES: [u8; FIVE_STATIC_VOTERS] = [101, 103, 107, 109, 113];
/// Frames one peer's queue holds before further frames to it are dropped as failed sends.
const QUEUE_DEPTH: usize = 256;
const INGRESS_CAPACITY: usize = 256;
/// Most kept `Accept` frames: one per peer and term.
const MAX_KEPT_ACCEPTS: usize = 64;
/// An address no listener binds, for the template input the listener settings are read from.
const TEMPLATE_PORT: u16 = 49_152;

fn ordering() -> std::sync::atomic::Ordering {
    std::sync::atomic::Ordering::Relaxed
}

fn capability(position: usize) -> crate::failures::Result<crate::fabric_transport::EndpointCapability> {
    crate::fabric_transport::EndpointCapability::from_secret_bytes(
        [FAST_SECRET_BYTES[position]; crate::fabric_transport::IROH_SECRET_KEY_BYTES],
        super::super::super::super::tests::test_ref("fastpath-live-listener-capability"),
    )
}

/// Bind the fast-path listener of voter `position` on loopback, admitting exactly `voters`.
pub(in super::super) async fn bind(position: usize, voters: &[&str]) -> crate::failures::Result<crate::fabric_transport::Listener> {
    let capability = capability(position)?;
    let address = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, TEMPLATE_PORT));
    let template = crate::fabric_transport::cross_process::tests::derived_endpoint(
        &capability.public_endpoint_identity(),
        address,
    )?;
    let template = crate::fabric_transport::cross_process::tests::client_input_for(template, voters[position]);
    let descriptor = &template.endpoint.descriptor;
    debug_assert!(position < voters.len());
    debug_assert!(!descriptor.listener_identity_ref.is_empty());
    crate::fabric_transport::Listener::bind(crate::fabric_transport::ListenerInput {
        profile: template.profile.clone(),
        protocol: crate::fabric_consistency::raft::fast_path_protocol(&template.protocol),
        capability,
        bind_addr: std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0)),
        listener_identity_ref: descriptor.listener_identity_ref.clone(),
        expected_peer_context_ref: descriptor.expected_peer_context_ref.clone(),
        locator_cohort_ref: descriptor.locator_cohort_ref.clone(),
        disclosure: descriptor.disclosure.clone(),
        validity: descriptor.validity.clone(),
        admission: crate::fabric_transport::EndpointAdmissionState::fully_active(),
        observed_tick: template.expected.observed_tick,
        admitted_peers: crate::fabric_transport::cross_process::tests::admitted_test_peers(voters),
    })
    .await
}

/// A client input dialing `endpoint` on the fast-path protocol as test peer `node_id`.
fn fast_input(endpoint: crate::fabric_transport::Endpoint, node_id: &str) -> crate::fabric_transport::ClientInput {
    let mut input = crate::fabric_transport::cross_process::tests::client_input_for(endpoint, node_id);
    input.protocol = crate::fabric_consistency::raft::fast_path_protocol(&input.protocol);
    input
}

pub(super) fn build_service_binding(
    descriptor: &molten_fastpath_core::acceleration::blueprint::ProfileDescriptor,
    state: &ReplicaState,
) -> molten_fastpath_core::acceleration::compose::berth::ServiceProfile {
    molten_fastpath_core::acceleration::compose::berth::ServiceProfile {
        schema: molten_fastpath_core::acceleration::compose::berth::SERVICE_PROFILE_SCHEMA.to_owned(),
        profile_id: format!("molten-kv-fastpath-{}-replica-service-v1", state.membership.voters.len()),
        group_ref: state.profile.group_binding_ref.clone(),
        selection: molten_fastpath_core::acceleration::compose::berth::ManifestSelection {
            acceleration: descriptor.identity.clone(),
            generation: descriptor.generation,
            source: molten_fastpath_core::acceleration::compose::berth::SelectionSource::GroupManifest,
        },
        replica: crate::fabric_consistency::fastpath::shell::replica_binding(descriptor, state),
        denied: molten_fastpath_core::acceleration::compose::berth::denied_capabilities().iter().copied().collect(),
    }
}

#[derive(Debug, Default)]
struct Counts {
    sent: Counter,
    received: Counter,
    failed: Counter,
    dropped: Counter,
}

#[derive(Default)]
struct Inner {
    links: std::collections::BTreeMap<String, tokio::sync::mpsc::Sender<Vec<u8>>>,
    inbound: Option<Pump>,
    is_isolated: bool,
    /// Per `(peer, term)`, the last `Accept` frame sent to that peer in that term.
    accepts: std::collections::BTreeMap<(String, u64), Vec<u8>>,
    /// Peers whose next `Accept` is held until the one after it has been queued.
    swaps: std::collections::BTreeMap<String, Option<Vec<u8>>>,
}

/// The wire handle: every clone is the same wire, so a restarted service binds the same one.
#[derive(Clone, Default)]
pub(in super::super) struct IrohChannel {
    inner: std::rc::Rc<std::cell::RefCell<Inner>>,
    counts: std::sync::Arc<Counts>,
}

async fn drain(
    port: std::sync::Arc<crate::fabric_consistency::raft::FastPathTransportPort>,
    peer: String,
    mut queue: tokio::sync::mpsc::Receiver<Vec<u8>>,
    counts: std::sync::Arc<Counts>,
) {
    while let Some(bytes) = queue.recv().await {
        match port.send(&peer, &bytes).await {
            Ok(_) => counts.sent.fetch_add(1, ordering()),
            Err(error) => {
                tracing::debug!(target: "molten_fastpath", %peer, %error, "fast-path live frame not delivered");
                counts.failed.fetch_add(1, ordering())
            }
        };
    }
}

impl IrohChannel {
    /// The wire of `node_id` over its bound fast-path `listener`, dialing every other voter at
    /// its published fast-path endpoint.
    pub(in super::super) fn bound(
        node_id: &str,
        listener: crate::fabric_transport::Listener,
        endpoints: &Endpoints,
    ) -> crate::failures::Result<Self> {
        let peers = endpoints
            .iter()
            .filter(|(peer, _)| peer.as_str() != node_id)
            .map(|(peer, endpoint)| (peer.clone(), fast_input(endpoint.clone(), node_id)))
            .collect::<std::collections::BTreeMap<_, _>>();
        let session_ref = peers
            .values()
            .next()
            .map(|input| input.session_ref.clone())
            .ok_or_else(|| crate::failures::Failure::invalid_harness("fast-path live wire has no peers"))?;
        let timeout = std::time::Duration::from_secs(CHILD_TIMEOUT_SECONDS);
        let port = std::sync::Arc::new(crate::fabric_consistency::raft::FastPathTransportPort::new(
            peers.clone(),
            timeout,
        )?);
        let wire = Self::default();
        let source = crate::fabric_consistency::raft::FastPathFrameSource::new(
            listener,
            crate::fabric_consistency::fastpath::shell::frame_sender,
        )?;
        let pump = Pump::spawn_source(source, crate::fabric_consistency::raft::ReplicaIngressConfig {
            session_ref,
            accept_timeout: timeout,
            event_cap: INGRESS_CAPACITY,
            delivery_cap: INGRESS_DELIVERY_LIMIT,
            delivery_window: INGRESS_DELIVERY_WINDOW,
        })?;
        let mut inner = wire.inner.borrow_mut();
        inner.inbound = Some(pump);
        for peer in peers.into_keys() {
            let (sender, queue) = tokio::sync::mpsc::channel(QUEUE_DEPTH);
            tokio::spawn(drain(std::sync::Arc::clone(&port), peer.clone(), queue, std::sync::Arc::clone(&wire.counts)));
            inner.links.insert(peer, sender);
        }
        drop(inner);
        debug_assert!(!node_id.is_empty());
        debug_assert!(wire.inner.borrow().inbound.is_some());
        Ok(wire)
    }

    pub(in super::super) fn counts(&self) -> super::super::codec::state::WireCounts {
        super::super::codec::state::WireCounts {
            sent: self.counts.sent.load(ordering()),
            received: self.counts.received.load(ordering()),
            failed: self.counts.failed.load(ordering()),
            dropped: self.counts.dropped.load(ordering()),
        }
    }

    pub(in super::super) fn set_isolated(&self, is_isolated: bool) {
        self.inner.borrow_mut().is_isolated = is_isolated;
    }

    pub(in super::super) fn swap_next_accepts(&self, to: &str) {
        self.inner.borrow_mut().swaps.insert(to.to_owned(), None);
    }

    /// The last `Accept` sent to `to` in the latest term before `term`.
    pub(in super::super) fn stale_accept(&self, to: &str, term: u64) -> Option<Vec<u8>> {
        let inner = self.inner.borrow();
        let earlier = inner.accepts.range((to.to_owned(), 0)..(to.to_owned(), term));
        earlier.last().map(|(_, bytes)| bytes.clone())
    }

    /// Queue canonical frame bytes to `to` as they are.
    pub(in super::super) fn send_bytes(&self, to: &str, bytes: Vec<u8>) {
        let inner = self.inner.borrow();
        let is_queued = inner.links.get(to).is_some_and(|link| link.try_send(bytes).is_ok());
        if !is_queued {
            self.counts.failed.fetch_add(1, ordering());
        }
    }

    /// Stop ingress and close the fast-path listener; queued outbound frames are abandoned.
    pub(in super::super) async fn shutdown(&self) -> crate::failures::Result<()> {
        let inbound = {
            let mut inner = self.inner.borrow_mut();
            inner.links.clear();
            inner.inbound.take()
        };
        let Some(inbound) = inbound else {
            return Ok(());
        };
        let listener = inbound.shutdown().await?.into_listener();
        listener.drain_and_close(crate::fabric_transport::ListenerDrainReason::OperatorRequest).await.map(|_| ())
    }

    /// Keep `bytes` as the latest `Accept` to its peer in its term, and apply a pending swap:
    /// the frames to queue now, in order.
    fn outbound(&self, frame: &Frame, bytes: Vec<u8>) -> Vec<Vec<u8>> {
        let is_accept =
            matches!(frame.message, crate::fabric_consistency::fastpath::shell::FastPathMessage::Accept { .. });
        if !is_accept {
            return vec![bytes];
        }
        let mut inner = self.inner.borrow_mut();
        if inner.accepts.len() < MAX_KEPT_ACCEPTS || inner.accepts.contains_key(&(frame.to.clone(), frame.term)) {
            inner.accepts.insert((frame.to.clone(), frame.term), bytes.clone());
        }
        match inner.swaps.remove(&frame.to) {
            None => vec![bytes],
            Some(None) => {
                inner.swaps.insert(frame.to.clone(), Some(bytes));
                Vec::new()
            }
            Some(Some(held)) => vec![bytes, held],
        }
    }
}

impl crate::fabric_consistency::fastpath::shell::FastPathTransport for IrohChannel {
    fn send_frame<'a>(
        &'a mut self,
        frame: &'a Frame,
    ) -> crate::fabric_consistency::fastpath::shell::FastPathSendFuture<'a> {
        let queued = crate::fabric_consistency::fastpath::shell::encode_frame(frame).map(|bytes| {
            for bytes in self.outbound(frame, bytes) {
                self.send_bytes(&frame.to, bytes);
            }
        });
        Box::pin(async move { queued })
    }

    fn receive_frame(&mut self) -> crate::failures::Result<Option<Frame>> {
        let mut inner = self.inner.borrow_mut();
        let is_isolated = inner.is_isolated;
        let Some(inbound) = inner.inbound.as_mut() else {
            return Ok(None);
        };
        while let Some(received) = inbound.try_next() {
            let frame = crate::fabric_consistency::fastpath::shell::decode_frame(&received.payload)
                .ok()
                .filter(|frame| frame.from == received.peer_id && !is_isolated);
            if let Some(frame) = frame {
                self.counts.received.fetch_add(1, ordering());
                return Ok(Some(frame));
            }
            self.counts.dropped.fetch_add(1, ordering());
        }
        Ok(None)
    }
}
