//! Bounded workload of one guest. The input's client member proposes each request while it is
//! the observed leader. Once every request is committed, whichever member is the observed leader
//! issues a linearizable read, at most once per leader term until one completes in this process.
//! Progress follows observed Raft state only; no external phase signal exists.

use super::*;

pub(super) struct Workload {
    requests: Vec<(String, String)>,
    command_schema_ref: String,
    read_ref: String,
    is_client: bool,
    read_term: Option<u64>,
    is_read_completed: bool,
}

impl Workload {
    pub(super) fn new(input: &GuestInput, node_id: &str) -> crate::failures::Result<Self> {
        let requests = input
            .requests
            .iter()
            .map(|label| request_refs(label))
            .collect::<crate::failures::Result<Vec<_>>>()?;
        Ok(Self {
            requests,
            command_schema_ref: crate::fabric_consistency::raft::tests::test_ref("live-cluster-command-schema"),
            read_ref: String::new(),
            is_client: input.client == node_id,
            read_term: None,
            is_read_completed: false,
        })
    }

    pub(super) fn command_schema_ref(&self) -> &str {
        &self.command_schema_ref
    }

    /// The command ref the workload proposed for `request_ref`.
    pub(super) fn command_ref(&self, request_ref: &str) -> crate::failures::Result<&str> {
        self.requests
            .iter()
            .find(|(request, _command)| request == request_ref)
            .map(|(_request, command)| command.as_str())
            .ok_or_else(|| crate::failures::Failure::invalid_harness("applied request is outside the guest workload"))
    }

    pub(super) const fn is_client(&self) -> bool {
        self.is_client
    }

    /// The request ref of the latest read attempt.
    pub(super) fn read_ref(&self) -> &str {
        &self.read_ref
    }

    /// The next workload event while this member is the observed leader.
    pub(super) fn next_event(&mut self, state: &ReplicaState) -> Option<ReplicaEvent> {
        if state.role != ReplicaRole::Leader {
            return None;
        }
        let unproposed = self
            .requests
            .iter()
            .find(|(request, _command)| !state.log.iter().any(|entry| &entry.request_ref == request));
        if let Some((request_ref, command_ref)) = unproposed.filter(|_request| self.is_client) {
            return Some(ReplicaEvent::Propose {
                request_ref: request_ref.clone(),
                command_ref: command_ref.clone(),
                command_schema_ref: self.command_schema_ref.clone(),
            });
        }
        let is_committed =
            self.requests.iter().all(|(request, _command)| state.completed_requests.contains_key(request));
        let is_read_due = is_committed && !self.is_read_completed && self.read_term != Some(state.current_term);
        if !is_read_due {
            return None;
        }
        let (read_ref, _command_ref) = request_refs(&format!("molten-guest-read-term-{}", state.current_term)).ok()?;
        self.read_term = Some(state.current_term);
        self.read_ref.clone_from(&read_ref);
        Some(ReplicaEvent::Read {
            request_ref: read_ref,
            mode: crate::fabric_consistency::ReadMode::Linearizable,
        })
    }

    pub(super) fn observe_read(&mut self) {
        self.is_read_completed = true;
    }

    /// Every request was applied by this member's application. The read is a cohort-level fact:
    /// some leader's `read` record, not a per-participant obligation.
    pub(super) fn is_complete(&self, applied_request_refs: &[String]) -> bool {
        self.requests.iter().all(|(request, _command)| applied_request_refs.contains(request))
    }
}
