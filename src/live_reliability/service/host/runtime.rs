use tokio::io::AsyncBufReadExt as _;
use tokio::io::AsyncReadExt as _;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostAdmission {
    pub run_id: String,
    pub endpoint: std::net::SocketAddr,
    pub max_connections: u64,
    pub peers: std::collections::BTreeMap<String, std::net::SocketAddr>,
    pub profile: super::super::super::profile::Register,
}

impl HostAdmission {
    pub fn validate(&self) -> crate::failures::Result<()> {
        super::super::super::profile::admit(&self.profile).map_err(|issue| {
            crate::failures::Failure::invalid_harness(format!("invalid registry workload: {issue:?}"))
        })?;
        let is_invalid_run_id = self.run_id.is_empty() || self.run_id.len() > 256;
        let is_invalid_endpoint =
            self.endpoint.port() == 0 || !(1..=MAX_CONCURRENT_CONNECTIONS).contains(&self.max_connections);
        if is_invalid_run_id || is_invalid_endpoint {
            return Err(crate::failures::Failure::invalid_harness("invalid bounded public registry host admission"));
        }
        let distinct_peers = self.peers.values().collect::<std::collections::BTreeSet<_>>().len();
        let is_invalid_peer_set = crate::fabric_consistency::raft::admitted_voter_count(self.peers.len()).is_none()
            || self.peers.values().any(|endpoint| endpoint.port() == 0);
        let profile_endpoints: std::collections::BTreeSet<_> = self.profile.endpoints.iter().cloned().collect();
        let configured_endpoints: std::collections::BTreeSet<_> =
            self.peers.values().map(ToString::to_string).collect();
        let is_endpoints_mismatch = distinct_peers != self.peers.len() || profile_endpoints != configured_endpoints;
        if is_invalid_peer_set || is_endpoints_mismatch {
            return Err(crate::failures::Failure::invalid_harness(
                "registry public endpoints do not match an exact three- or five-voter profile",
            ));
        }
        debug_assert_eq!(distinct_peers, self.peers.len());
        debug_assert_eq!(profile_endpoints, configured_endpoints);
        Ok(())
    }
}

pub struct Host {
    pub(in super::super) admission: HostAdmission,
    pub(in super::super) replica:
        crate::fabric_consistency::raft::ScopedLiveReplica<super::super::setup::launch::Ports>,
    pub(in super::super) ingress: crate::fabric_consistency::raft::ReplicaIngressPump,
    pub(in super::super) timers: tokio::sync::mpsc::Receiver<crate::fabric_consistency::raft::ReplicaEvent>,
    pub(in super::super) observations: tokio::sync::mpsc::Receiver<crate::fabric_consistency::raft::ReplicaObservation>,
    pub(in super::super) context: super::super::runner::session::Context,
    pub(in super::super) fail_stop: FailStop,
    /// Recoveries this host has run; each takes its quorum-read refs from its own round.
    pub(in super::super) recovery_rounds: u64,
    pub(in super::super) rebuild: Option<super::super::super::protocol::RebuildStatus>,
}

/// Sticky fail-stop latch. A quarantined replica (`ReplicaExecutionOutcome::Failed`) or a failed
/// snapshot stops the host once the current response is answered, whichever path observed it:
/// the serve loop, a public operation, its wait, or a forwarded exchange.
// r[impl molten.consensus.reliability_replay_and_failstop]
#[derive(Debug, Default)]
pub(in super::super) struct FailStop(Option<crate::failures::Failure>);

impl FailStop {
    /// `Applied` continues; `Denied` is an error its caller answers; `Failed` latches fail-stop.
    pub(in super::super) fn settle(
        &mut self,
        outcome: crate::fabric_consistency::raft::ReplicaExecutionOutcome,
    ) -> crate::failures::Result<()> {
        match outcome {
            crate::fabric_consistency::raft::ReplicaExecutionOutcome::Applied(_) => Ok(()),
            crate::fabric_consistency::raft::ReplicaExecutionOutcome::Denied { diagnostic, .. } => {
                Err(crate::failures::Failure::invalid_harness(diagnostic))
            }
            crate::fabric_consistency::raft::ReplicaExecutionOutcome::Failed(failed) => {
                Err(self.latch(quarantined(&failed.diagnostic)))
            }
        }
    }

    /// Latch `failure` unless an earlier one is latched, returning the latched failure.
    pub(in super::super) fn latch(&mut self, failure: crate::failures::Failure) -> crate::failures::Failure {
        self.0.get_or_insert(failure).clone()
    }

    pub(in super::super) fn latched(&self) -> Option<&crate::failures::Failure> {
        self.0.as_ref()
    }

    pub(in super::super) fn take(&mut self) -> Option<crate::failures::Failure> {
        self.0.take()
    }
}

fn quarantined(diagnostic: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("replica quarantined; host fail-stops: {diagnostic}"))
}

/// The response that ends a public operation once the replica handled its proposal or read, or
/// `None` to await the replica's observation. A quarantine latches fail-stop: the client hears an
/// uncertain outcome, because the failed effect may have happened, and the host stops after it.
pub(in super::super) fn operation_response(
    fail_stop: &mut FailStop,
    request: &super::super::super::protocol::Request,
    outcome: crate::fabric_consistency::raft::ReplicaExecutionOutcome,
) -> Option<super::super::super::protocol::Response> {
    match outcome {
        crate::fabric_consistency::raft::ReplicaExecutionOutcome::Applied(_) => None,
        crate::fabric_consistency::raft::ReplicaExecutionOutcome::Denied { diagnostic, .. } => {
            Some(denied(request, diagnostic))
        }
        crate::fabric_consistency::raft::ReplicaExecutionOutcome::Failed(failed) => {
            let failure = fail_stop.latch(quarantined(&failed.diagnostic));
            Some(super::super::super::protocol::uncertain(request, failure.to_string()))
        }
    }
}

/// Request scope checks that precede authority: the admitted run, cohort, profile and key. A
/// `Teardown` stops only the host it names: a signed teardown for one endpoint replayed to another
/// voter is denied there.
// r[impl molten.consensus.reliability_replay_and_failstop]
pub(in super::super) fn admit_scope(
    admission: &HostAdmission,
    request: &super::super::super::protocol::Request,
    object_key: &str,
) -> std::result::Result<(), String> {
    let endpoint = super::super::super::protocol::validate_request(request)?;
    if request.run_id != admission.run_id || !admission.peers.values().any(|peer| peer == &endpoint) {
        return Err("request-outside-admitted-host".into());
    }
    if request.phase == super::super::super::protocol::Phase::Teardown && endpoint != admission.endpoint {
        return Err("teardown-outside-local-endpoint".into());
    }
    if request.profile.as_ref() != Some(&admission.profile) {
        return Err("request-profile-substitution".into());
    }
    if let Some(operation) = &request.operation
        && operation.get("object_key").and_then(|value| value.as_str()) != Some(object_key)
    {
        return Err("request-outside-admitted-key".into());
    }
    Ok(())
}

/// The admitted endpoint of the leader this follower observes, or the pre-effect denial it answers
/// instead: with no observed admitted leader, or with itself recorded as leader while it is not,
/// nothing is sent on.
// r[impl molten.consensus.reliability_pre_effect_routing]
pub(in super::super) fn leader_route(
    admission: &HostAdmission,
    leader_id: Option<&str>,
    request: &super::super::super::protocol::Request,
) -> std::result::Result<std::net::SocketAddr, Box<super::super::super::protocol::Response>> {
    let route = |diagnostic: &str| Box::new(denied(request, diagnostic.into()));
    let endpoint = leader_id
        .and_then(|node| admission.peers.get(node))
        .copied()
        .ok_or_else(|| route(super::super::super::protocol::LEADER_NOT_OBSERVED))?;
    if endpoint == admission.endpoint {
        return Err(route(super::super::super::protocol::LEADER_NOT_CURRENT));
    }
    Ok(endpoint)
}

impl Host {
    pub(in super::super) fn new(
        admission: HostAdmission,
        replica: crate::fabric_consistency::raft::ScopedLiveReplica<super::super::setup::launch::Ports>,
        ingress: crate::fabric_consistency::raft::ReplicaIngressPump,
        channels: (
            tokio::sync::mpsc::Receiver<crate::fabric_consistency::raft::ReplicaEvent>,
            tokio::sync::mpsc::Receiver<crate::fabric_consistency::raft::ReplicaObservation>,
        ),
        context: super::super::runner::session::Context,
    ) -> Self {
        Self {
            rebuild: super::super::runner::probe::advance(None, super::super::runner::probe::is_rebuilding(&replica)),
            admission,
            replica,
            ingress,
            timers: channels.0,
            observations: channels.1,
            context,
            fail_stop: FailStop::default(),
            recovery_rounds: 0,
        }
    }
    pub fn observation(&self) -> crate::failures::Result<super::super::runner::diagnostics::HostObservation> {
        super::super::runner::diagnostics::observe(&self.replica, &self.context.source_gate, self.admission.endpoint)
    }
}

#[cfg(test)]
pub(in super::super) async fn receive(
    stream: &mut tokio::net::TcpStream,
) -> crate::failures::Result<super::super::super::protocol::Request> {
    parse_request(&read_frame(stream).await?)
}

/// Read one newline-terminated public request frame of bounded size.
async fn read_frame(stream: &mut tokio::net::TcpStream) -> crate::failures::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut reader = tokio::io::BufReader::new(stream).take(super::super::super::protocol::MAX_FRAME_BYTES + 1);
    reader.read_until(b'\n', &mut bytes).await.map_err(io_error)?;
    if bytes.len() as u64 > super::super::super::protocol::MAX_FRAME_BYTES || bytes.last() != Some(&b'\n') {
        return Err(crate::failures::Failure::invalid_harness("invalid bounded public request frame"));
    }
    Ok(bytes)
}

fn parse_request(frame: &[u8]) -> crate::failures::Result<super::super::super::protocol::Request> {
    serde_json::from_slice(frame).map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))
}

fn success(
    request: &super::super::super::protocol::Request,
    value: serde_json::Value,
) -> super::super::super::protocol::Response {
    super::super::super::protocol::response(request, super::super::super::protocol::Outcome::Ok, value, None)
}
fn denied(
    request: &super::super::super::protocol::Request,
    diagnostic: String,
) -> super::super::super::protocol::Response {
    super::super::super::protocol::response(
        request,
        super::super::super::protocol::Outcome::Fail,
        serde_json::Value::Null,
        Some(diagnostic),
    )
}
fn io_error(error: std::io::Error) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(error.to_string())
}

/// Simultaneous public connections a host may serve; later connections wait in the listen backlog.
const MAX_CONCURRENT_CONNECTIONS: u64 = 256;

#[path = "runtime/connections.rs"]
mod connections;
#[path = "runtime/dispatch.rs"]
pub(super) mod dispatch;
#[path = "runtime/listen.rs"]
mod listen;
#[path = "runtime/operation.rs"]
mod operation;
#[cfg(test)]
#[path = "runtime/routetests.rs"]
mod routetests;
