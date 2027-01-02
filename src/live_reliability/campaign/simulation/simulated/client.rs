//! The dry-run model of the public client protocol: quorum- and leader-gated reads and writes,
//! Raft-term fences, durable nonce markers and local-only teardown.

pub(super) fn answer(
    state: &mut super::State,
    request: &crate::live_reliability::protocol::Request,
    target: &str,
) -> crate::live_reliability::protocol::Response {
    let Some(node) = state.node_where(|member| member.endpoint == target) else {
        return crate::live_reliability::protocol::uncertain(request, "forward-target-outside-admitted-cohort".into());
    };
    let Some(member) = state.members.get(&node).filter(|member| member.running && member.rebooting_until.is_none())
    else {
        return crate::live_reliability::protocol::uncertain(request, "connection refused".into());
    };
    let (is_quorate, term, observes) = (state.quorum.contains(&node), member.term, member.observes);
    let rebuild = super::remote::rebuild_status(member, state.now_ns);
    debug_assert!(!node.is_empty());
    debug_assert!(!target.is_empty());
    match request.phase {
        crate::live_reliability::protocol::Phase::Probe => {
            let mut response =
                reply(request, crate::live_reliability::protocol::Outcome::Ok, serde_json::Value::Null, None);
            response.fence_term = Some(term);
            response.leader_id = state.leader.clone().filter(|_| observes);
            response.rebuild = rebuild;
            response
        }
        crate::live_reliability::protocol::Phase::Teardown => teardown(state, request, &node),
        crate::live_reliability::protocol::Phase::Invoke | crate::live_reliability::protocol::Phase::FinalRead => {
            invoke(state, request, &node, is_quorate)
        }
        crate::live_reliability::protocol::Phase::Setup | crate::live_reliability::protocol::Phase::Recover => {
            reply(request, crate::live_reliability::protocol::Outcome::Ok, serde_json::Value::Null, None)
        }
    }
}

/// The denial a member answers before any effect instead of reaching a quorate leader, as a host
/// does: no observed leader, a lost leader it still forwards to that is down, or no quorum behind
/// the leader or the member.
fn route(state: &super::State, node: &str, is_quorate: bool) -> Option<&'static str> {
    let is_observing = state.members.get(node).is_some_and(|member| member.observes);
    let Some(leader) = state.leader.as_deref().filter(|_| is_observing) else {
        return Some(crate::live_reliability::protocol::LEADER_NOT_OBSERVED);
    };
    if leader != node && !state.is_serving(leader) {
        return Some(crate::live_reliability::protocol::LEADER_UNREACHABLE);
    }
    (!is_quorate || !state.quorum.iter().any(|member| member == leader))
        .then_some("no quorum leader for the admitted group")
}

/// Admission (authentication and the durable nonce marker) precedes routing, as on a host.
fn invoke(
    state: &mut super::State,
    request: &crate::live_reliability::protocol::Request,
    node: &str,
    is_quorate: bool,
) -> crate::live_reliability::protocol::Response {
    let Some(authorization) = &request.authorization else {
        return denied(request, "authenticated client invocation required");
    };
    if !state.nonces.insert(authorization.nonce) {
        return denied(request, "replay nonce marker exists");
    }
    if let Some(denial) = route(state, node, is_quorate) {
        return denied(request, denial);
    }
    let operation = request.operation.as_ref();
    let function = operation.and_then(|value| value.get("function")).and_then(|value| value.as_str());
    if function != Some("write") {
        let value = serde_json::to_value(crate::live_reliability::generator::Value::from_option(state.value));
        return reply(
            request,
            crate::live_reliability::protocol::Outcome::Ok,
            value.unwrap_or(serde_json::Value::Null),
            None,
        );
    }
    if authorization.fence_term != state.term {
        return denied(request, "write fenced to Raft term that is not current");
    }
    let written = operation.and_then(|value| value.get("value")).and_then(|value| value.get("value"));
    state.value = written.and_then(serde_json::Value::as_i64);
    debug_assert_eq!(authorization.fence_term, state.term);
    debug_assert!(state.nonces.contains(&authorization.nonce));
    reply(request, crate::live_reliability::protocol::Outcome::Ok, serde_json::Value::Null, None)
}

fn teardown(
    state: &mut super::State,
    request: &crate::live_reliability::protocol::Request,
    node: &str,
) -> crate::live_reliability::protocol::Response {
    if request.authorization.is_none() {
        return denied(request, "authenticated client invocation required");
    }
    let is_local = state.members.get(node).is_some_and(|member| member.endpoint == request.endpoint);
    if !is_local {
        return denied(request, "teardown-outside-local-endpoint");
    }
    if let Some(member) = state.members.get_mut(node) {
        member.running = false;
    }
    reply(request, crate::live_reliability::protocol::Outcome::Ok, serde_json::Value::Null, None)
}

fn denied(
    request: &crate::live_reliability::protocol::Request,
    diagnostic: &str,
) -> crate::live_reliability::protocol::Response {
    reply(request, crate::live_reliability::protocol::Outcome::Fail, serde_json::Value::Null, Some(diagnostic))
}

fn reply(
    request: &crate::live_reliability::protocol::Request,
    outcome: crate::live_reliability::protocol::Outcome,
    value: serde_json::Value,
    diagnostic: Option<&str>,
) -> crate::live_reliability::protocol::Response {
    crate::live_reliability::protocol::response(request, outcome, value, diagnostic.map(str::to_owned))
}
