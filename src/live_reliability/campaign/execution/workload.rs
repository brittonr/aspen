//! Planned operations through the public client, with `molten reliability adapter` semantics: a
//! write is fenced to the term its endpoint reports to an unchallenged probe, every invocation is
//! signed with a fresh nonce, and the response is validated before it enters the history.

/// One wave's attempts plus every response that broke the client protocol.
pub struct Wave {
    pub attempts: Vec<super::super::recorder::Attempt>,
    pub violations: Vec<String>,
}

/// The unsigned request for `operation`'s attempt `ordinal`.
pub fn request(
    session: &super::super::effects::Session<'_>,
    operation: &crate::live_reliability::generator::PlannedOperation,
    ordinal: u32,
    phase: crate::live_reliability::protocol::Phase,
) -> crate::live_reliability::protocol::Request {
    let is_write = operation.function == crate::live_reliability::generator::Function::Write;
    let mut body = serde_json::json!({
        "id": operation.id,
        "attempt_id": crate::live_reliability::history::attempt_id(operation, ordinal),
        "process": operation.process,
        "object_key": operation.object_key,
        "function": if is_write { "write" } else { "read" },
    });
    if is_write {
        body["value"] = serde_json::to_value(operation.value).unwrap_or(serde_json::Value::Null);
    }
    unsigned(session, phase, &operation.endpoint, Some(body))
}

pub fn unsigned(
    session: &super::super::effects::Session<'_>,
    phase: crate::live_reliability::protocol::Phase,
    endpoint: &str,
    operation: Option<serde_json::Value>,
) -> crate::live_reliability::protocol::Request {
    let config = session.config();
    crate::live_reliability::protocol::Request {
        schema: crate::live_reliability::protocol::SCHEMA.into(),
        phase,
        run_id: config.cohort_run_id.clone(),
        endpoint: endpoint.into(),
        operation,
        deadline_ms: config.timing.request_deadline_ms,
        profile: Some(config.profile.clone()),
        authorization: None,
        probe: None,
    }
}

/// The Raft term and the observed leader `endpoint` reports to an unchallenged probe, when it
/// answers. The leader is `None` until that node observes one.
pub fn probe_view(session: &super::super::effects::Session<'_>, endpoint: &str) -> Option<(u64, Option<String>)> {
    let probe = unsigned(session, crate::live_reliability::protocol::Phase::Probe, endpoint, None);
    let response = session.ports.client.send(&probe, endpoint);
    let term = (response.outcome == crate::live_reliability::protocol::Outcome::Ok).then_some(response.fence_term);
    Some((term.flatten()?, response.leader_id))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ExchangeAccess {
    ReadOnly,
    WriteFenced,
}

/// Signs `request` (writes fenced to the reported term) and sends it to its own endpoint.
pub fn exchange(
    session: &super::super::effects::Session<'_>,
    request: &crate::live_reliability::protocol::Request,
    access: ExchangeAccess,
) -> (Option<crate::live_reliability::protocol::Request>, crate::live_reliability::protocol::Response) {
    let denied = |diagnostic: &str| {
        crate::live_reliability::protocol::response(
            request,
            crate::live_reliability::protocol::Outcome::Fail,
            serde_json::Value::Null,
            Some(diagnostic.into()),
        )
    };
    let fence_term = match access {
        ExchangeAccess::WriteFenced => probe_view(session, &request.endpoint).map(|(term, _)| term),
        ExchangeAccess::ReadOnly => Some(0),
    };
    let Some(fence_term) = fence_term else {
        return (None, denied("write-fence-term-unavailable"));
    };
    debug_assert!(!request.endpoint.is_empty());
    debug_assert!(access == ExchangeAccess::WriteFenced || fence_term == 0);
    match session.ports.client.sign(request, fence_term) {
        Ok(signed) => {
            let response = session.ports.client.send(&signed, &request.endpoint);
            (Some(signed), response)
        }
        Err(error) => (None, denied(&format!("client-signing-denied:{error}"))),
    }
}

/// One attempt, timed by the controller clock.
pub fn attempt(
    session: &super::super::effects::Session<'_>,
    operation: &crate::live_reliability::generator::PlannedOperation,
    ordinal: u32,
    phase: crate::live_reliability::protocol::Phase,
) -> (super::super::recorder::Attempt, Option<String>) {
    let started_ns = session.now_ns();
    let request = request(session, operation, ordinal, phase);
    let is_write = operation.function == crate::live_reliability::generator::Function::Write;
    let access = if is_write {
        ExchangeAccess::WriteFenced
    } else {
        ExchangeAccess::ReadOnly
    };
    let (signed, response) = exchange(session, &request, access);
    let validated = crate::live_reliability::protocol::validate_response(signed.as_ref().unwrap_or(&request), response);
    let (outcome, violation) = match validated {
        Ok(response) => (outcome(&response, is_write), None),
        Err(violation) => (crate::live_reliability::history::PublicOutcome::MalformedResponse, Some(violation)),
    };
    let attempt = super::super::recorder::Attempt {
        operation: operation.clone(),
        ordinal,
        started_ns,
        completed_ns: session.now_ns().max(started_ns),
        outcome,
    };
    debug_assert!(attempt.completed_ns >= attempt.started_ns);
    debug_assert_eq!(attempt.ordinal, ordinal);
    (attempt, violation)
}

fn outcome(
    response: &crate::live_reliability::protocol::Response,
    is_write: bool,
) -> crate::live_reliability::history::PublicOutcome {
    match response.outcome {
        crate::live_reliability::protocol::Outcome::Ok if is_write => {
            crate::live_reliability::history::PublicOutcome::Acknowledged(None)
        }
        crate::live_reliability::protocol::Outcome::Ok => {
            match serde_json::from_value::<crate::live_reliability::generator::Value>(response.value.clone()) {
                Ok(value) => crate::live_reliability::history::PublicOutcome::Acknowledged(Some(value)),
                Err(_) => crate::live_reliability::history::PublicOutcome::MalformedResponse,
            }
        }
        crate::live_reliability::protocol::Outcome::Fail => {
            crate::live_reliability::history::PublicOutcome::PreEffectDenied
        }
        crate::live_reliability::protocol::Outcome::Info => crate::live_reliability::history::PublicOutcome::Timeout,
    }
}

/// Runs `operations` (at most the admitted concurrency, distinct processes) concurrently, each
/// with its bounded retries in its own process slot.
pub fn wave(
    session: &super::super::effects::Session<'_>,
    operations: &[crate::live_reliability::generator::PlannedOperation],
    phase: crate::live_reliability::protocol::Phase,
) -> Wave {
    let results: Vec<Wave> = std::thread::scope(|scope| {
        let handles: Vec<_> =
            operations.iter().map(|operation| scope.spawn(move || retried(session, operation, phase))).collect();
        handles.into_iter().filter_map(|handle| handle.join().ok()).collect()
    });
    Wave {
        attempts: results.iter().flat_map(|result| result.attempts.iter().cloned()).collect(),
        violations: results.into_iter().flat_map(|result| result.violations).collect(),
    }
}

/// `operation`'s attempts: the first, then a retry under the same logical operation (each bound to
/// the attempt before it) while the last outcome [`is_retryable`], the admitted attempt count
/// lasts, and the profile's recovery timeout since the first attempt has not elapsed. Each retry
/// waits one probe interval; an uncertain read is retried only while its endpoint names a leader
/// that itself answers a probe, so a member that is down, or a follower still forwarding to a lost
/// leader, adds no further uncertain outcome.
// r[impl molten.testing.live_cohort_bounded_retries]
pub fn retried(
    session: &super::super::effects::Session<'_>,
    operation: &crate::live_reliability::generator::PlannedOperation,
    phase: crate::live_reliability::protocol::Phase,
) -> Wave {
    let profile = session.admitted.profile.profile();
    let timeout_ns = profile.recovery.timeout_ms.saturating_mul(super::super::effects::NS_PER_MS);
    let deadline_ns = session.now_ns().saturating_add(timeout_ns);
    let mut wave = Wave {
        attempts: Vec::new(),
        violations: Vec::new(),
    };
    for ordinal in 0..profile.evidence.max_attempts_per_operation {
        if wave.attempts.last().is_some_and(|previous| !may_retry(session, previous, deadline_ns)) {
            break;
        }
        let (attempt, violation) = attempt(session, operation, ordinal, phase);
        wave.attempts.push(attempt);
        wave.violations.extend(violation);
    }
    wave
}

/// Whether a retry may follow `attempt`. A definite pre-effect denial took no effect, so any
/// operation retries it; an uncertain read changes nothing either. An uncertain write is never
/// retried: the operator retries one only once the pinned checker's treatment of an uncertain
/// write and its retry as independent possible effects is confirmed, so its first uncertain
/// outcome stays final. A malformed response is a protocol violation, never retried.
pub fn is_retryable(attempt: &super::super::recorder::Attempt) -> bool {
    match attempt.outcome {
        crate::live_reliability::history::PublicOutcome::PreEffectDenied => true,
        crate::live_reliability::history::PublicOutcome::Timeout => {
            attempt.operation.function == crate::live_reliability::generator::Function::Read
        }
        crate::live_reliability::history::PublicOutcome::Acknowledged(_)
        | crate::live_reliability::history::PublicOutcome::Pending
        | crate::live_reliability::history::PublicOutcome::Disconnected
        | crate::live_reliability::history::PublicOutcome::LostResponse
        | crate::live_reliability::history::PublicOutcome::MalformedResponse => false,
    }
}

fn may_retry(
    session: &super::super::effects::Session<'_>,
    previous: &super::super::recorder::Attempt,
    deadline_ns: u64,
) -> bool {
    if !is_retryable(previous) {
        return false;
    }
    session.ports.clock.sleep_ms(session.config().timing.probe_interval_ms);
    let is_uncertain = previous.outcome == crate::live_reliability::history::PublicOutcome::Timeout;
    session.now_ns() <= deadline_ns && (!is_uncertain || is_led(session, &previous.operation.endpoint))
}

/// Whether `endpoint` names a leader whose own endpoint answers a probe.
fn is_led(session: &super::super::effects::Session<'_>, endpoint: &str) -> bool {
    let leader = probe_view(session, endpoint).and_then(|(_, leader)| leader);
    let host = leader.and_then(|leader| session.config().hosts.iter().find(|host| host.node == leader));
    host.is_some_and(|host| probe_view(session, &host.endpoint).is_some())
}

/// Plan operations of one phase segment, chunked into waves of the admitted concurrency.
pub(in super::super) fn waves(
    plan: &crate::live_reliability::generator::OperationPlan,
    range: core::ops::Range<usize>,
    concurrency: usize,
) -> impl Iterator<Item = &[crate::live_reliability::generator::PlannedOperation]> {
    plan.operations[range].chunks(concurrency.max(1))
}
