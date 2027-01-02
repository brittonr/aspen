//! A bound live listener endpoint.

/// A live listener bound to its endpoint and subscribed to its topic.
///
/// The bound ticket is final once the listener is bound: it names the stable
/// endpoint and the addresses the endpoint actually bound. A shell publishes it
/// before serving, so a separate peer can send while the listener waits.
pub struct BoundControlLiveListener<'a> {
    input: super::super::vocabulary::requests::ControlLiveServeInput<'a>,
    state_root: crate::node_state::DirectoryRoot,
    identity: crate::credential::Identity,
    router: iroh::protocol::Router,
    topic: iroh_gossip::api::GossipTopic,
    bound_endpoint_id: String,
    live_ticket: super::super::access::entitlements::ControlLiveTicket,
}

impl BoundControlLiveListener<'_> {
    /// The bound live ticket value.
    pub fn live_ticket_value(&self) -> &preserves::IOValue {
        &self.live_ticket.value
    }

    /// The bound Iroh endpoint id, as `iroh:<id>`.
    pub fn bound_endpoint_id(&self) -> &str {
        &self.bound_endpoint_id
    }

    /// Serve until the event bound or the per-event timeout, drain once, and
    /// shut the endpoint down.
    pub async fn serve(self) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveServe> {
        self.serve_until(std::future::pending()).await?.ok_or_else(|| {
            crate::failures::Failure::invalid_harness("live listener cancelled without a shutdown signal")
        })
    }

    /// Finish endpoint shutdown on an explicit owner signal without fabricating a serve receipt.
    pub async fn serve_until<F>(
        mut self,
        shutdown: F,
    ) -> crate::failures::Result<Option<super::super::vocabulary::transits::ControlLiveServe>>
    where
        F: Future<Output = ()>,
    {
        let served = super::super::listen::endpoints::serve_node_control_live_listener_with_topic(
            &self.state_root,
            &self.input,
            &mut self.topic,
            super::super::listen::endpoints::EndpointIdentityInput {
                node_id: &self.identity.node_id,
                logical_endpoint_id: &self.identity.endpoint_id,
                bound_endpoint_id: &self.bound_endpoint_id,
            },
        );
        let served = tokio::select! {
            biased;
            () = shutdown => Ok(None),
            result = served => result.map(Some),
        };
        self.router.shutdown().await.map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("live Iroh serve router shutdown failed: {error}"))
        })?;
        let Some(mut served) = served? else {
            return Ok(None);
        };
        served.live_ticket_ref = Some(self.live_ticket.ticket_ref);
        served.live_ticket_value = Some(self.live_ticket.value);
        debug_assert!(!served.listener_receipt_ref.is_empty());
        debug_assert!(served.live_ticket_ref.is_some());
        Ok(Some(served))
    }
}

/// Bind the live endpoint, record the bound ticket, and subscribe to the topic.
// r[impl molten.outside_in.real_stack]
pub async fn bind_control_live_listener<'a>(
    input: &super::super::vocabulary::requests::ControlLiveServeInput<'a>,
) -> crate::failures::Result<BoundControlLiveListener<'a>> {
    let state_root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    super::super::store::storage::validate_state_root(input.state_root)?;
    super::super::store::storage::validate_node_id(input.topic)?;
    super::super::records::guards::validate_listener_event_limit(input.max_events)?;
    super::super::records::guards::validate_loop_request_limit(input.max_requests_per_tick)?;
    super::super::store::storage::ensure_state_layout(&state_root)?;
    let identity = crate::credential::parse_identity(&super::super::store::storage::read_preserves(
        &state_root,
        &crate::node_state::RelativePath::parse(super::super::vocabulary::settings::IDENTITY_FILE)?,
    )?)?;
    let lookup = iroh::address_lookup::memory::MemoryLookup::new();
    let endpoint = super::super::listen::endpoints::live_gossip_endpoint(
        &lookup,
        Some(super::super::listen::endpoints::stable_live_endpoint_secret(&state_root, &identity)?),
        input.bind_addr,
    )
    .await?;
    let bound_endpoint_id = format!("iroh:{}", endpoint.id());
    let live_ticket = super::super::listen::endpoints::live_ticket_for_bound_endpoint(
        &state_root,
        &identity,
        input.topic,
        &endpoint.addr(),
    )?;
    lookup.add_endpoint_info(endpoint.addr());
    let gossip = iroh_gossip::Gossip::builder().spawn(endpoint.clone());
    let router = iroh::protocol::Router::builder(endpoint).accept(iroh_gossip::ALPN, gossip.clone()).spawn();
    let topic = gossip
        .subscribe(super::super::listen::endpoints::control_live_topic_id(input.topic), Vec::new())
        .await
        .map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("live Iroh serve subscribe failed: {error}"))
        })?;
    debug_assert!(bound_endpoint_id.starts_with("iroh:"));
    debug_assert!(!live_ticket.ticket_ref.is_empty());
    Ok(BoundControlLiveListener {
        input: *input,
        state_root,
        identity,
        router,
        topic,
        bound_endpoint_id,
        live_ticket,
    })
}
