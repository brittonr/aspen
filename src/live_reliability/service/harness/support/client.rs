//! Public client over the bounded TCP protocol. It signs every invocation like the in-repo
//! authenticated adapter: a fresh nonce, the exact unsigned request, and for writes the Raft term
//! an unchallenged probe reports.

const DEADLINE_MS: u64 = 10_000;
const RETRY_INTERVAL: std::time::Duration = std::time::Duration::from_millis(50);

/// The signing client's session: its key, its verified scope and its operation sequence.
pub(in super::super) struct Session {
    key: iroh::SecretKey,
    grant: crate::live_reliability::authority::VerifiedGrant,
    profile: crate::live_reliability::profile::Register,
    operations: std::cell::Cell<u64>,
}

impl Session {
    /// The client holds the shared client key and verifies its scope through one node's grant.
    pub(in super::super) fn new(
        root: &crate::node_state::DirectoryRoot,
        profile: crate::live_reliability::profile::Register,
    ) -> crate::failures::Result<Self> {
        Ok(Self {
            key: iroh::SecretKey::from_bytes(&super::super::support::cohort::CLIENT_SECRET),
            grant: crate::live_reliability::authority::load(root)?,
            profile,
            operations: std::cell::Cell::new(0),
        })
    }

    /// A signed linearizable read addressed to `endpoint`.
    pub(in super::super) fn read(
        &self,
        endpoint: std::net::SocketAddr,
    ) -> crate::failures::Result<crate::live_reliability::protocol::Request> {
        let operation = self.operation("read", None);
        self.signed(self.unsigned(crate::live_reliability::protocol::Phase::Invoke, endpoint, Some(operation)), 0)
    }

    /// A signed write of `value` addressed to `endpoint`, fenced to `fence_term`.
    pub(in super::super) fn write(
        &self,
        endpoint: std::net::SocketAddr,
        value: i64,
        fence_term: u64,
    ) -> crate::failures::Result<crate::live_reliability::protocol::Request> {
        let operation = self.operation("write", Some(serde_json::json!({"type": "integer", "value": value})));
        self.signed(
            self.unsigned(crate::live_reliability::protocol::Phase::Invoke, endpoint, Some(operation)),
            fence_term,
        )
    }

    /// A signed local teardown naming the host at `endpoint`.
    pub(in super::super) fn teardown(
        &self,
        endpoint: std::net::SocketAddr,
    ) -> crate::failures::Result<crate::live_reliability::protocol::Request> {
        self.signed(self.unsigned(crate::live_reliability::protocol::Phase::Teardown, endpoint, None), 0)
    }

    /// A signed recovery addressed to `endpoint`, answered within `deadline_ms`.
    pub(in super::super) fn recover(
        &self,
        endpoint: std::net::SocketAddr,
        deadline_ms: u64,
    ) -> crate::failures::Result<crate::live_reliability::protocol::Request> {
        let mut request = self.unsigned(crate::live_reliability::protocol::Phase::Recover, endpoint, None);
        request.deadline_ms = deadline_ms;
        self.signed(request, 0)
    }

    /// Retry fresh recoveries addressed to `endpoint` until one is answered ready.
    pub(in super::super) fn recovered(
        &self,
        endpoint: std::net::SocketAddr,
        bound: std::time::Duration,
    ) -> crate::failures::Result<crate::live_reliability::protocol::Response> {
        let last = std::cell::RefCell::new(None);
        let answered = eventually(bound, "a recovery is answered", || {
            let response = send(&self.recover(endpoint, DEADLINE_MS).ok()?, endpoint);
            let is_answered = response.outcome == crate::live_reliability::protocol::Outcome::Ok;
            last.replace(Some(response.clone()));
            is_answered.then_some(response)
        });
        with_last_answer(answered, last.into_inner())
    }

    /// The Raft term `endpoint` reports to an unchallenged probe, when it answers.
    pub(in super::super) fn term(&self, endpoint: std::net::SocketAddr) -> Option<u64> {
        let probe = self.unsigned(crate::live_reliability::protocol::Phase::Probe, endpoint, None);
        let response = send(&probe, endpoint);
        (response.outcome == crate::live_reliability::protocol::Outcome::Ok)
            .then_some(response.fence_term)
            .flatten()
    }

    /// The leader and Raft term `endpoint` reports to an unchallenged probe, when it answers and
    /// knows a leader. A member still in its rebuild floor knows none.
    pub(in super::super) fn leader(&self, endpoint: std::net::SocketAddr) -> Option<(String, u64)> {
        let probe = self.unsigned(crate::live_reliability::protocol::Phase::Probe, endpoint, None);
        let response = send(&probe, endpoint);
        if response.outcome != crate::live_reliability::protocol::Outcome::Ok {
            return None;
        }
        response.leader_id.zip(response.fence_term)
    }

    /// A fresh write through `endpoint`, fenced to the term it reports, retried until it commits.
    pub(in super::super) fn committed_write(
        &self,
        endpoint: std::net::SocketAddr,
        value: i64,
        bound: std::time::Duration,
    ) -> crate::failures::Result<(crate::live_reliability::protocol::Request, u64)> {
        let last = std::cell::RefCell::new(None);
        let committed = eventually(bound, "a write commits", || {
            let term = self.term(endpoint)?;
            let request = self.write(endpoint, value, term).ok()?;
            let response = send(&request, endpoint);
            let is_committed = response.outcome == crate::live_reliability::protocol::Outcome::Ok;
            last.replace(Some(response));
            is_committed.then_some((request, term))
        });
        with_last_answer(committed, last.into_inner())
    }

    /// Retry fresh reads through `target` until one is answered with the current value.
    pub(in super::super) fn answered_read(
        &self,
        target: std::net::SocketAddr,
        addressed: std::net::SocketAddr,
        bound: std::time::Duration,
    ) -> crate::failures::Result<crate::live_reliability::protocol::Response> {
        let last = std::cell::RefCell::new(None);
        let answered = eventually(bound, "a read is answered", || {
            let response = send(&self.read(addressed).ok()?, target);
            let is_answered = response.outcome == crate::live_reliability::protocol::Outcome::Ok;
            last.replace(Some(response.clone()));
            is_answered.then_some(response)
        });
        with_last_answer(answered, last.into_inner())
    }

    fn unsigned(
        &self,
        phase: crate::live_reliability::protocol::Phase,
        endpoint: std::net::SocketAddr,
        operation: Option<serde_json::Value>,
    ) -> crate::live_reliability::protocol::Request {
        crate::live_reliability::protocol::Request {
            schema: crate::live_reliability::protocol::SCHEMA.into(),
            phase,
            run_id: super::super::support::cohort::RUN_ID.into(),
            endpoint: endpoint.to_string(),
            operation,
            deadline_ms: DEADLINE_MS,
            profile: Some(self.profile.clone()),
            authorization: None,
            probe: None,
        }
    }

    fn operation(&self, function: &str, value: Option<serde_json::Value>) -> serde_json::Value {
        let sequence = self.operations.get() + 1;
        self.operations.set(sequence);
        let mut operation = serde_json::json!({
            "id": format!("operation-{sequence}"), "process": super::super::support::cohort::CLIENT_PROCESS,
            "object_key": super::super::support::cohort::OBJECT_KEY, "function": function,
        });
        if let Some(value) = value {
            operation["value"] = value;
        }
        operation
    }

    fn signed(
        &self,
        mut request: crate::live_reliability::protocol::Request,
        fence_term: u64,
    ) -> crate::failures::Result<crate::live_reliability::protocol::Request> {
        let nonce = iroh::SecretKey::generate().to_bytes();
        request.authorization = Some(crate::live_reliability::authority::sign_request(
            &self.key,
            &self.grant,
            &request,
            nonce,
            fence_term,
        )?);
        Ok(request)
    }
}

/// Send one request to `target`, bounded by its own deadline. Transport loss is an uncertain
/// response, never an error.
pub(in super::super) fn send(
    request: &crate::live_reliability::protocol::Request,
    target: std::net::SocketAddr,
) -> crate::live_reliability::protocol::Response {
    crate::live_reliability::client::execute_at(request, target)
}

/// Poll `attempt` until it yields a value, within `bound`. Each attempt is itself bounded.
pub(in super::super) fn eventually<T>(
    bound: std::time::Duration,
    condition: &str,
    mut attempt: impl FnMut() -> Option<T>,
) -> crate::failures::Result<T> {
    let mut deadline = crate::fabric_time::SupervisionDeadline::after(bound)?;
    while !deadline.is_expired()? {
        if let Some(value) = attempt() {
            return Ok(value);
        }
        std::thread::sleep(RETRY_INTERVAL);
    }
    Err(super::super::support::cohort::invalid(format!("timed out waiting until {condition}")))
}

/// Name the last answer a timed-out retry loop saw.
fn with_last_answer<T>(
    result: crate::failures::Result<T>,
    last: Option<crate::live_reliability::protocol::Response>,
) -> crate::failures::Result<T> {
    result.map_err(|error| super::super::support::cohort::invalid(format!("{error}; last answer: {last:?}")))
}

/// Resend `request` to `target` until it is answered definitively. Only for requests whose denial
/// precedes every effect, so a resend cannot change the answer.
pub(in super::super) fn definitive(
    request: &crate::live_reliability::protocol::Request,
    target: std::net::SocketAddr,
    bound: std::time::Duration,
) -> crate::live_reliability::protocol::Response {
    let answer = eventually(bound, "a definitive answer", || {
        let response = send(request, target);
        (response.outcome != crate::live_reliability::protocol::Outcome::Info).then_some(response)
    });
    answer.unwrap_or_else(|_| send(request, target))
}

/// Whether `response` is a pre-effect denial whose diagnostic names `cause`.
pub(in super::super) fn is_denied_by(response: &crate::live_reliability::protocol::Response, cause: &str) -> bool {
    response.outcome == crate::live_reliability::protocol::Outcome::Fail
        && response.diagnostic.as_deref().is_some_and(|text| text.contains(cause))
}
