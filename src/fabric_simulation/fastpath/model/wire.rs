//! Frames in flight: Raft envelopes and the fast path's own message family beside them.
//!
//! A frame's descriptor names its kind, its decisive fields and its endpoints, never a send
//! counter, so a recorded schedule still names the same deliveries after the shrinker removes an
//! unrelated choice.

/// What a frame carries.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum Payload {
    Raft(Box<molten_raft_core::model::ReplicaMessageEnvelope>),
    /// A client's request for workload operation `index`.
    Request(usize),
    Acknowledgement(Box<molten_fastpath_core::acceleration::accept::PositionedAcknowledgement>),
    Report(Box<molten_fastpath_core::acceleration::recover::RecoveryReport>),
    /// The recovered order a leader installs when its view resumes.
    Install {
        view: u64,
        recovered: Vec<usize>,
    },
}

/// One frame between two replicas; a request comes from the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct Frame {
    pub from: usize,
    pub to: usize,
    pub payload: Payload,
}

/// The client endpoint of request frames.
pub(in super::super) const CLIENT: usize = usize::MAX;

impl Frame {
    /// The kind and decisive fields of the frame, without its endpoints.
    pub(in super::super) fn descriptor(&self, operation_of: impl Fn(&str) -> Option<usize>) -> String {
        match &self.payload {
            Payload::Raft(envelope) => raft_descriptor(&envelope.message),
            Payload::Request(index) => format!("request:{}", super::super::model::names::operation_id(*index)),
            Payload::Acknowledgement(ack) => {
                let operation = operation_of(&ack.acknowledgement.operation.command_ref)
                    .map_or_else(|| "unknown".to_owned(), super::super::model::names::operation_id);
                format!("ack:{operation}:v{}:p{}", ack.acknowledgement.acceleration_view, ack.position)
            }
            Payload::Report(report) => format!("report:v{}:n{}", report.base_view, report.accepted.len()),
            Payload::Install { view, recovered } => format!("install:v{view}:n{}", recovered.len()),
        }
    }

    /// The choice-id suffix naming this frame's delivery.
    pub(in super::super) fn route(&self, descriptor: &str) -> String {
        let from = if self.from == CLIENT {
            "client".to_owned()
        } else {
            super::super::model::names::node_id(self.from)
        };
        format!("{descriptor}:{from}>{}", super::super::model::names::node_id(self.to))
    }
}

fn raft_descriptor(message: &molten_raft_core::model::Message) -> String {
    match message {
        molten_raft_core::model::Message::RequestVote {
            term, last_log_index, ..
        } => format!("raft-vote:t{term}:i{last_log_index}"),
        molten_raft_core::model::Message::VoteResponse { term, granted, .. } => {
            format!("raft-vote-reply:t{term}:{granted}")
        }
        molten_raft_core::model::Message::PreVote {
            term, last_log_index, ..
        } => format!("raft-pre-vote:t{term}:i{last_log_index}"),
        molten_raft_core::model::Message::PreVoteResponse { term, granted, .. } => {
            format!("raft-pre-vote-reply:t{term}:{granted}")
        }
        molten_raft_core::model::Message::AppendEntries {
            term,
            prev_log_index,
            entries,
            leader_commit,
            ..
        } => format!("raft-append:t{term}:i{prev_log_index}:n{}:c{leader_commit}", entries.len()),
        molten_raft_core::model::Message::AppendResponse {
            term,
            success,
            match_index,
            ..
        } => format!("raft-append-reply:t{term}:{success}:m{match_index}"),
        molten_raft_core::model::Message::RecoveryQuery { term, .. } => format!("raft-recovery-query:t{term}"),
        molten_raft_core::model::Message::RecoveryReport { term, .. } => format!("raft-recovery-report:t{term}"),
        molten_raft_core::model::Message::ReadProbe { term, .. } => format!("raft-read-probe:t{term}"),
        molten_raft_core::model::Message::ReadAcknowledgement { term, .. } => format!("raft-read-ack:t{term}"),
        molten_raft_core::model::Message::InstallSnapshot { term, .. } => format!("raft-snapshot:t{term}"),
        molten_raft_core::model::Message::SnapshotResponse { term, .. } => format!("raft-snapshot-reply:t{term}"),
        molten_raft_core::model::Message::RebuildRequired {
            term,
            acknowledged_index,
            ..
        } => format!("raft-rebuild-required:t{term}:i{acknowledged_index}"),
        molten_raft_core::model::Message::TimeoutNow { term, .. } => format!("raft-timeout-now:t{term}"),
    }
}
