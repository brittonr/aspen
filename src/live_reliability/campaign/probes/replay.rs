//! Stale-epoch fencing on real hosts: capture a committed signed write, fail its member over,
//! replay the captured request verbatim to the survivors and, after restart, to the member; every
//! replay must be denied before any effect, while a re-signed retry commits in a later term.

pub const SCHEMA: &str = "molten.live-cohort-replay-transcript.v1";
/// Fresh signed attempts a capture or retry may take before the phase gives up.
const MAX_ATTEMPTS: usize = 64;

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Capture,
    SameTermReplay,
    FailoverStop,
    FailoverRetry,
    FailoverReplay,
    Restart,
    RestartReplay,
    ResignedRetry,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub kind: Kind,
    pub endpoint: String,
    pub at_ns: u64,
    pub request: Option<crate::live_reliability::protocol::Request>,
    pub response: Option<crate::live_reliability::protocol::Response>,
    /// The remote exit status of a failover stop or restart.
    pub exit: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transcript {
    pub schema: String,
    pub run_id: String,
    pub member: String,
    pub steps: Vec<Step>,
    pub after: super::super::verify::Cohort,
}

// r[impl molten.testing.live_cohort_campaign]
pub fn run(session: &super::super::effects::Session<'_>) -> Result<Transcript, super::super::Denial> {
    let admitted = session.admitted;
    let super::super::config::Scenario::StaleEpochReplay { member } = &admitted.config.scenario else {
        return Err(super::super::Denial::new("scenario-is-not-a-replay"));
    };
    super::super::verify::preflight(session)?;
    let host = admitted.host(member).ok_or_else(|| super::super::Denial::new("replay-member"))?;
    let survivors: Vec<&super::super::config::Host> =
        admitted.config.hosts.iter().filter(|h| h.node != *member).collect();
    let value = admitted.config.profile.values[0];
    let mut steps = Vec::new();
    let (captured, attempts) = committed(session, &host.endpoint, value, Kind::Capture)?;
    steps.extend(attempts);
    steps.push(resend(session, &captured, &host.endpoint, Kind::SameTermReplay));
    steps.push(remote(session, host, &super::super::actions::Action::KillStop, Kind::FailoverStop));
    steps.extend(committed(session, &survivors[0].endpoint, value, Kind::FailoverRetry)?.1);
    steps.extend(
        survivors
            .iter()
            .map(|survivor| resend(session, &captured, &survivor.endpoint, Kind::FailoverReplay)),
    );
    steps.push(remote(session, host, &super::super::actions::Action::Start, Kind::Restart));
    super::super::verify::cohort(session, "replay-restart");
    steps.push(resend(session, &captured, &host.endpoint, Kind::RestartReplay));
    steps.extend(committed(session, &host.endpoint, value, Kind::ResignedRetry)?.1);
    debug_assert!(!steps.is_empty());
    debug_assert!(!survivors.is_empty());
    Ok(Transcript {
        schema: SCHEMA.into(),
        run_id: admitted.config.run_id.clone(),
        member: member.clone(),
        steps,
        after: super::super::verify::cohort(session, "replay-after"),
    })
}

/// Fresh signed writes through `endpoint` until one commits; returns it with every attempt.
fn committed(
    session: &super::super::effects::Session<'_>,
    endpoint: &str,
    value: i64,
    kind: Kind,
) -> Result<(crate::live_reliability::protocol::Request, Vec<Step>), super::super::Denial> {
    let mut attempts = Vec::with_capacity(MAX_ATTEMPTS);
    for attempt in 0..MAX_ATTEMPTS {
        let body = serde_json::json!({"id":format!("replay:{kind:?}:{attempt}"),
            "process":session.config().profile.clients[0],"object_key":session.config().profile.keys[0],
            "function":"write","value":{"type":"integer","value":value}});
        let request = super::super::workload::unsigned(
            session,
            crate::live_reliability::protocol::Phase::Invoke,
            endpoint,
            Some(body),
        );
        let (signed, response) =
            super::super::workload::exchange(session, &request, super::super::workload::ExchangeAccess::WriteFenced);
        let is_ok = response.outcome == crate::live_reliability::protocol::Outcome::Ok;
        attempts.push(step(session, kind, endpoint, signed.clone(), Some(response)));
        if let (true, Some(signed)) = (is_ok, signed) {
            debug_assert!(!attempts.is_empty());
            debug_assert!(attempts.len() <= MAX_ATTEMPTS);
            return Ok((signed, attempts));
        }
        session.ports.clock.sleep_ms(session.config().timing.probe_interval_ms);
    }
    Err(super::super::Denial::new(format!("replay-{kind:?}-never-committed")))
}

/// Sends the captured, already-committed request again to `target`.
fn resend(
    session: &super::super::effects::Session<'_>,
    captured: &crate::live_reliability::protocol::Request,
    target: &str,
    kind: Kind,
) -> Step {
    let response = session.ports.client.send(captured, target);
    step(session, kind, target, Some(captured.clone()), Some(response))
}

fn remote(
    session: &super::super::effects::Session<'_>,
    host: &super::super::config::Host,
    action: &super::super::actions::Action,
    kind: Kind,
) -> Step {
    let output = session.run(host, action);
    let mut recorded = step(session, kind, &host.endpoint, None, None);
    recorded.exit = Some(output.exit);
    recorded
}

fn step(
    session: &super::super::effects::Session<'_>,
    kind: Kind,
    endpoint: &str,
    request: Option<crate::live_reliability::protocol::Request>,
    response: Option<crate::live_reliability::protocol::Response>,
) -> Step {
    Step {
        kind,
        endpoint: endpoint.into(),
        at_ns: session.now_ns(),
        request,
        response,
        exit: None,
    }
}

mod check;

pub use check::validate;
