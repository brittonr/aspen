#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod read;
mod replication;
mod snapshot;

use super::*;

pub(super) fn dispatch(transition: &mut MessagePlan<'_>, from: String, message: Message) -> crate::denial::Result<()> {
    match message {
        message @ (Message::RecoveryQuery { .. } | Message::RecoveryReport { .. }) => {
            rejoin::dispatch(transition, from, message)
        }
        message @ (Message::RequestVote { .. } | Message::VoteResponse { .. }) => {
            dispatch_election(transition, from, message)
        }
        message @ (Message::PreVote { .. } | Message::PreVoteResponse { .. }) => {
            dispatch_pre_vote(transition, from, message)
        }
        message @ (Message::AppendEntries { .. } | Message::AppendResponse { .. }) => {
            dispatch_replication(transition, from, message)
        }
        message @ (Message::ReadProbe { .. } | Message::ReadAcknowledgement { .. }) => {
            dispatch_read(transition, from, message)
        }
        message @ (Message::InstallSnapshot { .. } | Message::SnapshotResponse { .. }) => {
            dispatch_snapshot(transition, from, message)
        }
        Message::RebuildRequired {
            term,
            acknowledged_index,
            acknowledged_term,
            ..
        } => diskloss::notice::receive(transition, diskloss::notice::RebuildAlert {
            term,
            acknowledged_index,
            acknowledged_term,
        }),
        Message::TimeoutNow { term, leader_id, .. } => {
            election::handoff::handle_timeout_now(transition, election::handoff::TimeoutNowInput {
                from,
                term,
                leader_id,
            })
        }
    }
}

fn dispatch_election(transition: &mut MessagePlan<'_>, from: String, message: Message) -> crate::denial::Result<()> {
    match message {
        Message::RequestVote {
            term,
            candidate_id,
            last_log_index,
            last_log_term,
            ..
        } => election::handle_request_vote(transition, election::VoteRequestInput {
            from,
            term,
            candidate_id,
            last_log_index,
            last_log_term,
        }),
        Message::VoteResponse {
            term,
            voter_id,
            granted,
            config_epoch,
            ..
        } => election::handle_vote_response(transition, election::VoteResponseInput {
            from,
            term,
            voter_id,
            is_granted: granted,
            config_epoch,
        }),
        Message::AppendEntries { .. }
        | Message::RecoveryQuery { .. }
        | Message::RecoveryReport { .. }
        | Message::PreVote { .. }
        | Message::PreVoteResponse { .. }
        | Message::AppendResponse { .. }
        | Message::ReadProbe { .. }
        | Message::ReadAcknowledgement { .. }
        | Message::InstallSnapshot { .. }
        | Message::SnapshotResponse { .. }
        | Message::RebuildRequired { .. }
        | Message::TimeoutNow { .. } => {
            Err(crate::denial::ReplicaError::Denied("election dispatch admitted a non-election message"))
        }
    }
}

fn dispatch_pre_vote(transition: &mut MessagePlan<'_>, from: String, message: Message) -> crate::denial::Result<()> {
    match message {
        Message::PreVote {
            term,
            candidate_id,
            round_ref,
            last_log_index,
            last_log_term,
            ..
        } => {
            election::poll::handle_request(transition, election::poll::PreVoteRequestInput {
                from,
                term,
                candidate_id,
                round_ref,
                last_log_index,
                last_log_term,
            });
            Ok(())
        }
        Message::PreVoteResponse {
            term,
            voter_id,
            round_ref,
            granted,
            config_epoch,
            ..
        } => election::poll::handle_response(transition, election::poll::PreVoteResponseInput {
            from,
            term,
            voter_id,
            round_ref,
            is_granted: granted,
            config_epoch,
        }),
        Message::RequestVote { .. }
        | Message::VoteResponse { .. }
        | Message::AppendEntries { .. }
        | Message::RecoveryQuery { .. }
        | Message::RecoveryReport { .. }
        | Message::AppendResponse { .. }
        | Message::ReadProbe { .. }
        | Message::ReadAcknowledgement { .. }
        | Message::InstallSnapshot { .. }
        | Message::SnapshotResponse { .. }
        | Message::RebuildRequired { .. }
        | Message::TimeoutNow { .. } => {
            Err(crate::denial::ReplicaError::Denied("pre-vote dispatch admitted a non-pre-vote message"))
        }
    }
}

fn dispatch_replication(transition: &mut MessagePlan<'_>, from: String, message: Message) -> crate::denial::Result<()> {
    match message {
        Message::AppendEntries {
            term,
            leader_id,
            prev_log_index,
            prev_log_term,
            entries,
            leader_commit,
            ..
        } => replication::handle_append_entries(transition, replication::AppendEntriesInput {
            from,
            term,
            leader_id,
            prev_log_index,
            prev_log_term,
            entries,
            leader_commit,
        }),
        Message::AppendResponse {
            term,
            follower_id,
            success,
            request_prev_log_index,
            match_index,
            conflict_index,
            config_epoch,
            ..
        } => replication::handle_append_response(transition, replication::AppendResponseInput {
            from,
            term,
            follower_id,
            is_success: success,
            request_prev_log_index,
            match_index,
            conflict_index,
            config_epoch,
        }),
        Message::RequestVote { .. }
        | Message::RecoveryQuery { .. }
        | Message::RecoveryReport { .. }
        | Message::VoteResponse { .. }
        | Message::PreVote { .. }
        | Message::PreVoteResponse { .. }
        | Message::ReadProbe { .. }
        | Message::ReadAcknowledgement { .. }
        | Message::InstallSnapshot { .. }
        | Message::SnapshotResponse { .. }
        | Message::RebuildRequired { .. }
        | Message::TimeoutNow { .. } => {
            Err(crate::denial::ReplicaError::Denied("replication dispatch admitted a non-replication message"))
        }
    }
}

fn dispatch_snapshot(transition: &mut MessagePlan<'_>, from: String, message: Message) -> crate::denial::Result<()> {
    match message {
        Message::InstallSnapshot {
            term,
            leader_id,
            snapshot: installed,
            ..
        } => snapshot::handle_install(transition, snapshot::InstallInput {
            from,
            term,
            leader_id,
            snapshot: *installed,
        }),
        Message::SnapshotResponse {
            term,
            follower_id,
            snapshot_index,
            accepted,
            ..
        } => snapshot::handle_response(transition, snapshot::ResponseInput {
            from,
            term,
            follower_id,
            snapshot_index,
            is_accepted: accepted,
        }),
        Message::RequestVote { .. }
        | Message::RecoveryQuery { .. }
        | Message::RecoveryReport { .. }
        | Message::VoteResponse { .. }
        | Message::PreVote { .. }
        | Message::PreVoteResponse { .. }
        | Message::AppendEntries { .. }
        | Message::AppendResponse { .. }
        | Message::ReadProbe { .. }
        | Message::ReadAcknowledgement { .. }
        | Message::RebuildRequired { .. }
        | Message::TimeoutNow { .. } => {
            Err(crate::denial::ReplicaError::Denied("snapshot dispatch admitted a non-snapshot message"))
        }
    }
}

fn dispatch_read(transition: &mut MessagePlan<'_>, from: String, message: Message) -> crate::denial::Result<()> {
    match message {
        Message::ReadProbe {
            term,
            leader_id,
            request_ref,
            ..
        } => read::handle_probe(transition, read::ProbeInput {
            from,
            term,
            leader_id,
            request_ref,
        }),
        Message::ReadAcknowledgement {
            term,
            follower_id,
            request_ref,
            config_epoch,
            ..
        } => read::handle_acknowledgement(transition, read::AcknowledgementInput {
            from,
            term,
            follower_id,
            request_ref,
            config_epoch,
        }),
        Message::RequestVote { .. }
        | Message::RecoveryQuery { .. }
        | Message::RecoveryReport { .. }
        | Message::VoteResponse { .. }
        | Message::PreVote { .. }
        | Message::PreVoteResponse { .. }
        | Message::AppendEntries { .. }
        | Message::AppendResponse { .. }
        | Message::InstallSnapshot { .. }
        | Message::SnapshotResponse { .. }
        | Message::RebuildRequired { .. }
        | Message::TimeoutNow { .. } => {
            Err(crate::denial::ReplicaError::Denied("read dispatch admitted a non-read message"))
        }
    }
}
