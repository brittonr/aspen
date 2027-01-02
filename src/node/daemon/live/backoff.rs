//! Bounded live publish attempts.

pub(in super::super) async fn publish_with_retries(
    input: &super::super::vocabulary::offers::ControlLiveSendInput<'_>,
    state_root: Option<&crate::node_state::DirectoryRoot>,
    receiver_addr: &iroh::EndpointAddr,
    ticket: &super::super::access::entitlements::ControlLiveTicket,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
) -> crate::failures::Result<super::super::online::sending::SendRetryOutcome> {
    let effective_max_attempts = super::super::checks::tuning::effective_live_send_max_attempts(input);
    let attempt_cap = usize::try_from(effective_max_attempts).map_err(|_| {
        crate::failures::Failure::invalid_harness("node control live send attempts exceed usize capacity")
    })?;
    let mut retry_receipt_refs = Vec::with_capacity(attempt_cap);
    let mut retry_receipt_values = Vec::with_capacity(attempt_cap);
    let mut diagnostics = Vec::with_capacity(attempt_cap);
    let mut published = None;
    for attempt in 1..=effective_max_attempts {
        match attempt_control_live_send(input, state_root, receiver_addr, envelope).await? {
            Ok(receipt) => {
                published = Some(receipt);
                break;
            }
            Err(diagnostic) => {
                let attempt_diagnostics = vec![format!(
                    "node control live send attempt {attempt}/{} failed: {diagnostic}",
                    effective_max_attempts
                )];
                diagnostics.extend(attempt_diagnostics.iter().cloned());
                let retry_value = super::super::encoding::sends::live_send_retry_receipt_value(
                    &super::super::encoding::sends::LiveSendRetryReceiptValueInput {
                        decision: if attempt == effective_max_attempts {
                            "deny"
                        } else {
                            "fail"
                        },
                        attempt,
                        max_attempts: effective_max_attempts,
                        from_peer: input.from_peer,
                        ticket,
                        envelope,
                        diagnostics: &attempt_diagnostics,
                    },
                )?;
                let retry_ref = crate::codec::canonical_hash(&retry_value)?;
                if let Some(state_root) = state_root {
                    super::super::store::storage::write_preserves(
                        state_root,
                        &super::super::store::paths::control_live_send_retry_receipt_path(&retry_ref)?,
                        &retry_value,
                    )?;
                    super::super::store::storage::import_artifact(state_root, &retry_value)?;
                }
                retry_receipt_refs.push(retry_ref);
                retry_receipt_values.push(retry_value);
            }
        }
    }
    debug_assert_eq!(retry_receipt_refs.len(), retry_receipt_values.len());
    debug_assert!(retry_receipt_refs.len() <= attempt_cap);
    Ok(super::super::online::sending::SendRetryOutcome {
        published,
        retry_receipt_refs,
        retry_receipt_values,
        diagnostics,
    })
}

fn resolve_live_sender_secret(
    state_root: Option<&crate::node_state::DirectoryRoot>,
    receiver_addr: &iroh::EndpointAddr,
) -> crate::failures::Result<Option<iroh::SecretKey>> {
    let Some(root) = state_root else {
        return Ok(None);
    };
    let identity = crate::credential::parse_identity(&super::super::store::storage::read_preserves(
        root,
        &crate::node_state::RelativePath::parse(super::super::vocabulary::settings::IDENTITY_FILE)?,
    )?)?;
    let own_secret = super::super::listen::endpoints::stable_live_endpoint_secret(root, &identity)?;
    if own_secret.public() != receiver_addr.id {
        Ok(Some(own_secret))
    } else {
        Ok(Some(super::super::listen::endpoints::loopback_sender_endpoint_secret(root, &identity)?))
    }
}

async fn publish_over_joined_topic(
    input: &super::super::vocabulary::offers::ControlLiveSendInput<'_>,
    sender_gossip: &iroh_gossip::Gossip,
    receiver_addr: &iroh::EndpointAddr,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
) -> std::result::Result<super::super::vocabulary::transits::ControlLiveIngressPublish, String> {
    let topic_id = super::super::listen::endpoints::control_live_topic_id(&envelope.topic);
    let join_timeout =
        std::time::Duration::from_millis(super::super::checks::tuning::effective_live_send_join_timeout_ms(input));
    debug_assert!(!envelope.topic.is_empty());
    debug_assert!(!input.from_peer.is_empty());
    let join_result =
        tokio::time::timeout(join_timeout, sender_gossip.subscribe_and_join(topic_id, vec![receiver_addr.id])).await;
    match join_result {
        Err(_) => Err(format!(
            "live Iroh node control send timed out joining topic {} at endpoint {}",
            envelope.topic, receiver_addr.id
        )),
        Ok(Err(error)) => Err(format!(
            "live Iroh node control send join failed for topic {} endpoint {}: {error}",
            envelope.topic, receiver_addr.id
        )),
        Ok(Ok(sender_topic)) => {
            let (sender, _receiver_unused) = sender_topic.split();
            let published = super::super::online::publishing::publish_control_live_ingress(
                &super::super::vocabulary::requests::ControlLiveIngressPublishInput {
                    sender: &sender,
                    envelope_value: &envelope.value,
                    node_id: input.from_peer,
                    topology_profile_ref: super::super::checks::tuning::selected_topology_profile_ref(input),
                    transport_profile_ref: super::super::checks::tuning::selected_transport_profile_ref(input),
                    effective_max_attempts: Some(super::super::checks::tuning::effective_live_send_max_attempts(input)),
                    effective_join_timeout_ms: Some(super::super::checks::tuning::effective_live_send_join_timeout_ms(
                        input,
                    )),
                },
            )
            .await;
            if published.is_ok() {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            published.map_err(|error| format!("live Iroh node control send publish failed: {error}"))
        }
    }
}

async fn attempt_control_live_send(
    input: &super::super::vocabulary::offers::ControlLiveSendInput<'_>,
    state_root: Option<&crate::node_state::DirectoryRoot>,
    receiver_addr: &iroh::EndpointAddr,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
) -> crate::failures::Result<std::result::Result<super::super::vocabulary::transits::ControlLiveIngressPublish, String>>
{
    let lookup = iroh::address_lookup::memory::MemoryLookup::new();
    lookup.add_endpoint_info(receiver_addr.clone());
    let sender_secret = resolve_live_sender_secret(state_root, receiver_addr)?;
    let sender_endpoint =
        match super::super::listen::endpoints::live_gossip_endpoint(&lookup, sender_secret, input.bind_addr).await {
            Ok(endpoint) => endpoint,
            Err(error) => return Ok(Err(format!("live Iroh sender endpoint failed: {error}"))),
        };
    lookup.add_endpoint_info(sender_endpoint.addr());
    let sender_gossip = iroh_gossip::Gossip::builder().spawn(sender_endpoint.clone());
    let sender_router = iroh::protocol::Router::builder(sender_endpoint)
        .accept(iroh_gossip::ALPN, sender_gossip.clone())
        .spawn();
    let mut result = publish_over_joined_topic(input, &sender_gossip, receiver_addr, envelope).await;
    if let Err(error) = sender_router.shutdown().await {
        let diagnostic = format!("live Iroh sender router shutdown failed: {error}");
        if result.is_ok() {
            return Ok(Err(diagnostic));
        }
        result = result.map_err(|existing| format!("{existing}; {diagnostic}"));
    }
    debug_assert!(!envelope.envelope_ref.is_empty());
    debug_assert!(!input.from_peer.is_empty());
    Ok(result)
}
