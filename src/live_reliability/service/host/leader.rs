#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerProbe {
    pub public_key: String,
    pub source_binding_ref: String,
    pub transport_session_ref: String,
}

pub(in super::super) async fn forward_probe(
    host: &mut super::super::runner::runtime::Host,
    request: &super::super::super::protocol::Request,
) -> super::super::super::protocol::Response {
    match peer_currentness(host, request).await {
        Ok(()) => super::super::super::protocol::response(
            request,
            super::super::super::protocol::Outcome::Ok,
            serde_json::Value::Null,
            None,
        ),
        Err(error) => super::super::super::protocol::uncertain(request, error.to_string()),
    }
}

async fn peer_currentness(
    host: &mut super::super::runner::runtime::Host,
    request: &super::super::super::protocol::Request,
) -> crate::failures::Result<()> {
    let node = host
        .replica
        .state()
        .leader_id
        .clone()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("leader not observed"))?;
    let endpoint = *host
        .admission
        .peers
        .get(&node)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("leader outside admitted endpoint cohort"))?;
    if endpoint == host.admission.endpoint {
        return Err(crate::failures::Failure::invalid_harness("observed leader not current"));
    }
    let peer = host
        .context
        .peer_probes
        .get(&node)
        .cloned()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("leader probe key outside signed cohort"))?;
    let mut describe = request.clone();
    describe.endpoint = endpoint.to_string();
    describe.authorization = None;
    describe.operation = None;
    describe.probe = None;
    let response = super::forwarding::exchange_at(host, &describe, endpoint).await;
    if response.outcome != super::super::super::protocol::Outcome::Ok {
        return Err(crate::failures::Failure::invalid_harness("leader readiness selectors unavailable"));
    }
    let mut challenge: super::super::super::authority::Challenge = serde_json::from_value(response.value)
        .map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))?;
    if challenge.node_id != node
        || challenge.endpoint != endpoint.to_string()
        || challenge.source_binding_ref != peer.source_binding_ref
    {
        return Err(crate::failures::Failure::invalid_harness("leader probe selectors outside signed cohort"));
    }
    challenge.nonce = iroh::SecretKey::generate().to_bytes();
    describe.probe = Some(challenge.clone());
    let response = super::forwarding::exchange_at(host, &describe, endpoint).await;
    if response.outcome != super::super::super::protocol::Outcome::Ok {
        return Err(crate::failures::Failure::invalid_harness("leader signed quorum readiness unavailable"));
    }
    let signed: super::super::super::authority::SignedProbe = serde_json::from_value(response.value)
        .map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))?;
    let proof = super::super::super::authority::verify_peer_probe(&peer.public_key, &signed, &challenge)?;
    let state = host.replica.state();
    let is_group_mismatch = !proof.ready
        || proof.group_ref != state.profile.group_binding_ref
        || proof.membership_ref != state.membership.membership_ref;
    let is_session_mismatch = proof.generation != state.profile.service_generation
        || proof.transport_session_ref != peer.transport_session_ref;
    if is_group_mismatch || is_session_mismatch {
        return Err(crate::failures::Failure::invalid_harness("leader signed probe is not current for this group"));
    }
    debug_assert!(proof.ready);
    debug_assert_ne!(endpoint, host.admission.endpoint);
    host.context.require_current("probe")
}
