//! Inbound conversion from [`super::types::WireMessage`] to `molten_raft_core::model::Message`.

macro_rules! convert_inbound_variants {
    (
        $message:expr;
        $( $variant:ident { $( $field:ident ),* $(,)? } ),* $(,)?
    ) => {
        match $message {
            $(
                super::types::WireMessage::$variant { $( $field ),* } => Self::$variant { $( $field ),* },
            )*
            super::types::WireMessage::RecoveryReport {
                term,
                peer_id,
                round_ref,
                observation_ref,
                from_index,
                last_log_index,
                commit_index,
                entries,
                snapshot,
                config_epoch,
                fencing_epoch,
            } => Self::RecoveryReport {
                term,
                peer_id,
                round_ref,
                observation_ref,
                from_index,
                last_log_index,
                commit_index,
                entries: entries.into_iter().map(molten_raft_core::model::ReplicatedEntry::from).collect(),
                snapshot: snapshot.map(|s| Box::new(molten_raft_core::model::ReplicaSnapshot::from(*s))),
                config_epoch,
                fencing_epoch,
            },
            super::types::WireMessage::AppendEntries {
                term,
                leader_id,
                prev_log_index,
                prev_log_term,
                entries,
                leader_commit,
                config_epoch,
                fencing_epoch,
            } => Self::AppendEntries {
                term,
                leader_id,
                prev_log_index,
                prev_log_term,
                entries: entries.into_iter().map(molten_raft_core::model::ReplicatedEntry::from).collect(),
                leader_commit,
                config_epoch,
                fencing_epoch,
            },
            super::types::WireMessage::InstallSnapshot {
                term,
                leader_id,
                snapshot,
                config_epoch,
                fencing_epoch,
            } => Self::InstallSnapshot {
                term,
                leader_id,
                snapshot: Box::new(molten_raft_core::model::ReplicaSnapshot::from(*snapshot)),
                config_epoch,
                fencing_epoch,
            },
        }
    };
}

impl From<super::types::WireMessage> for molten_raft_core::model::Message {
    fn from(message: super::types::WireMessage) -> Self {
        convert_inbound_variants!(
            message;
            RecoveryQuery { term, requester_id, round_ref, from_index, is_barrier, config_epoch, fencing_epoch },
            RequestVote { term, candidate_id, last_log_index, last_log_term, config_epoch, fencing_epoch },
            VoteResponse { term, voter_id, granted, config_epoch, fencing_epoch },
            PreVote { term, candidate_id, round_ref, last_log_index, last_log_term, config_epoch, fencing_epoch },
            PreVoteResponse { term, voter_id, round_ref, granted, config_epoch, fencing_epoch },
            AppendResponse { term, follower_id, success, request_prev_log_index, match_index, conflict_index, config_epoch, fencing_epoch },
            ReadProbe { term, leader_id, request_ref, required_index, config_epoch, fencing_epoch },
            ReadAcknowledgement { term, follower_id, request_ref, config_epoch, fencing_epoch },
            SnapshotResponse { term, follower_id, snapshot_index, accepted, config_epoch, fencing_epoch },
            RebuildRequired { term, leader_id, acknowledged_index, acknowledged_term, config_epoch, fencing_epoch },
            TimeoutNow { term, leader_id, config_epoch, fencing_epoch },
        )
    }
}
