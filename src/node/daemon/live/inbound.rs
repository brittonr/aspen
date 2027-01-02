//! Live ingress receive helpers: the first gossip event and receive diagnostics.

use n0_future::StreamExt;

pub(in super::super) async fn receive_first_live_ingress_event(
    state_root: &crate::node_state::DirectoryRoot,
    receiver: &mut iroh_gossip::api::GossipTopic,
    target: super::super::online::receiving::LiveIngressTarget<'_>,
) -> crate::failures::Result<super::super::vocabulary::transits::ControlLiveIngressReceive> {
    for _ in 0..super::super::vocabulary::settings::MAX_CONTROL_LIVE_LISTENER_EVENTS {
        let Some(event) = receiver.next().await else {
            return Err(crate::failures::Failure::invalid_harness(
                "live Iroh receiver closed before node control envelope arrived",
            ));
        };
        let event = event
            .map_err(|error| crate::failures::Failure::invalid_harness(format!("live Iroh receive failed: {error}")))?;
        if let Some(received) =
            super::super::online::receiving::receive_control_live_ingress_event_with_root(state_root, &event, target)?
        {
            return Ok(received);
        }
    }
    Err(crate::failures::Failure::invalid_harness(
        "live Iroh receiver exceeded bounded event scan before node control envelope arrived",
    ))
}

pub(in super::super) fn live_receive_diagnostics(
    target: super::super::online::receiving::LiveIngressTarget<'_>,
    delivered_from: &str,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if let Err(error) = super::super::listen::endpoints::validate_iroh_endpoint_id(delivered_from) {
        diagnostics.push(format!("node control live receive invalid transport peer identity: {error}"));
    }
    if envelope.transport != super::super::vocabulary::settings::LIVE_CONTROL_INGRESS_TRANSPORT {
        diagnostics.push(format!(
            "node control live receive requires transport {LIVE_CONTROL_INGRESS_TRANSPORT}, got {}",
            envelope.transport,
            LIVE_CONTROL_INGRESS_TRANSPORT = super::super::vocabulary::settings::LIVE_CONTROL_INGRESS_TRANSPORT
        ));
    }
    if envelope.topic != target.topic {
        diagnostics.push(format!(
            "node control live receive topic {} does not match subscribed topic {}",
            envelope.topic, target.topic
        ));
    }
    if envelope.to_node != target.receiver_node {
        diagnostics.push(format!(
            "node control live receive target {} does not match receiver {}",
            envelope.to_node, target.receiver_node
        ));
    }
    if envelope.peer_bootstrap_refs.is_empty() {
        diagnostics.push("node control live receive peer bootstrap refs missing".to_string());
    }
    if envelope.authority_refs.is_empty() || envelope.request.authority_refs.is_empty() {
        diagnostics.push("node control live receive authority refs missing".to_string());
    }
    if envelope.policy_refs.is_empty() || envelope.request.policy_refs.is_empty() {
        diagnostics.push("node control live receive policy refs missing".to_string());
    }
    if envelope.resource_refs.is_empty() || envelope.request.resource_refs.is_empty() {
        diagnostics.push("node control live receive resource refs missing".to_string());
    }
    debug_assert!(!target.topic.is_empty());
    debug_assert!(!envelope.envelope_ref.is_empty());
    diagnostics
}
