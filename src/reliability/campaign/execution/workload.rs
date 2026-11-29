//! Planned operations through the public client, with `molten reliability adapter` semantics: a
//! write is fenced to the term its endpoint reports to an unchallenged probe, every invocation is
//! signed with a fresh nonce, and the response is validated before it enters the history.

/// `RELIABILITY_SNAPSHOT_THRESHOLD_ENTRIES` in the live recipe: a lagging member must be sent a
/// snapshot once more entries than this commit while it is down.
pub const SNAPSHOT_THRESHOLD_ENTRIES: usize = 2_048;

/// One wave's attempts plus every response that broke the client protocol.
pub struct Wave {
    pub attempts: Vec<super::recorder::Attempt>,
    pub violations: Vec<String>,
}

/// The unsigned request for `operation`'s attempt `ordinal`.
pub fn request(
    session: &super::effects::Session<'_>,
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
    session: &super::effects::Session<'_>,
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

/// The Raft term `endpoint` reports to an unchallenged probe, when it answers.
pub fn term(session: &super::effects::Session<'_>, endpoint: &str) -> Option<u64> {
    let probe = unsigned(session, crate::live_reliability::protocol::Phase::Probe, endpoint, None);
    let response = session.ports.client.send(&probe, endpoint);
    (response.outcome == crate::live_reliability::protocol::Outcome::Ok)
        .then_some(response.fence_term)
        .flatten()
}

/// Signs `request` (writes fenced to the reported term) and sends it to its own endpoint.
pub fn exchange(
    session: &super::effects::Session<'_>,
    request: &crate::live_reliability::protocol::Request,
    is_write: bool,
) -> (Option<crate::live_reliability::protocol::Request>, crate::live_reliability::protocol::Response) {
    let denied = |diagnostic: &str| {
        crate::live_reliability::protocol::response(
            request,
            crate::live_reliability::protocol::Outcome::Fail,
            serde_json::Value::Null,
            Some(diagnostic.into()),
        )
    };
    let fence_term = if is_write {
        term(session, &request.endpoint)
    } else {
        Some(0)
    };
    let Some(fence_term) = fence_term else {
        return (None, denied("write-fence-term-unavailable"));
    };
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
    session: &super::effects::Session<'_>,
    operation: &crate::live_reliability::generator::PlannedOperation,
    ordinal: u32,
    phase: crate::live_reliability::protocol::Phase,
) -> (super::recorder::Attempt, Option<String>) {
    let started_ns = session.now_ns();
    let request = request(session, operation, ordinal, phase);
    let is_write = operation.function == crate::live_reliability::generator::Function::Write;
    let (signed, response) = exchange(session, &request, is_write);
    let validated = crate::live_reliability::protocol::validate_response(signed.as_ref().unwrap_or(&request), response);
    let (outcome, violation) = match validated {
        Ok(response) => (outcome(&response, is_write), None),
        Err(violation) => (crate::live_reliability::history::PublicOutcome::MalformedResponse, Some(violation)),
    };
    let attempt = super::recorder::Attempt {
        operation: operation.clone(),
        ordinal,
        started_ns,
        completed_ns: session.now_ns().max(started_ns),
        outcome,
    };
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

/// Runs `operations` (at most the admitted concurrency, distinct processes) concurrently.
pub fn wave(
    session: &super::effects::Session<'_>,
    operations: &[crate::live_reliability::generator::PlannedOperation],
    phase: crate::live_reliability::protocol::Phase,
) -> Wave {
    let results: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = operations
            .iter()
            .map(|operation| scope.spawn(move || attempt(session, operation, 0, phase)))
            .collect();
        handles.into_iter().filter_map(|handle| handle.join().ok()).collect()
    });
    let violations = results.iter().filter_map(|(_, violation)| violation.clone()).collect();
    Wave {
        attempts: results.into_iter().map(|(attempt, _)| attempt).collect(),
        violations,
    }
}

/// Plan operations of one phase segment, chunked into waves of the admitted concurrency.
pub(super) fn waves(
    plan: &crate::live_reliability::generator::OperationPlan,
    range: core::ops::Range<usize>,
    concurrency: usize,
) -> impl Iterator<Item = &[crate::live_reliability::generator::PlannedOperation]> {
    plan.operations[range].chunks(concurrency.max(1))
}

/// Snapshot catch-up needs one member down (process restart) and more fault-phase writes than the
/// snapshot threshold, so its log falls behind the leader's compacted prefix.
pub(super) fn require_snapshot_catch_up(
    plan: &crate::live_reliability::generator::OperationPlan,
    fault: &crate::live_reliability::fault::Mechanism,
) -> Result<usize, super::Denial> {
    if !matches!(fault, crate::live_reliability::fault::Mechanism::ProcessRestart { .. }) {
        return Err(super::Denial::new("snapshot-catch-up-needs-one-member-down"));
    }
    let writes = plan
        .operations
        .iter()
        .filter(|operation| {
            operation.phase == crate::live_reliability::generator::Phase::Fault
                && operation.function == crate::live_reliability::generator::Function::Write
        })
        .count();
    if writes <= SNAPSHOT_THRESHOLD_ENTRIES {
        return Err(super::Denial::new(format!("snapshot-catch-up-writes:{writes}")));
    }
    Ok(writes)
}
