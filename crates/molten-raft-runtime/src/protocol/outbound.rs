//! Outbound conversion from `molten_raft_core::model::Message` to [`super::types::WireMessage`].

macro_rules! convert_outbound_variants {
    (
        $message:expr;
        $( $variant:ident { copy: [ $( $copy_field:ident ),* $(,)? ], clone: [ $( $clone_field:ident ),* $(,)? ] } ),* $(,)?
    ) => {
        match $message {
            $(
                molten_raft_core::model::Message::$variant {
                    $( $copy_field, )*
                    $( $clone_field, )*
                } => Self::$variant {
                    $( $copy_field: *$copy_field, )*
                    $( $clone_field: $clone_field.clone(), )*
                },
            )*
            molten_raft_core::model::Message::RecoveryReport {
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
                term: *term,
                peer_id: peer_id.clone(),
                round_ref: round_ref.clone(),
                observation_ref: observation_ref.clone(),
                from_index: *from_index,
                last_log_index: *last_log_index,
                commit_index: *commit_index,
                entries: entries.iter().map(super::types::WireEntry::from).collect(),
                snapshot: snapshot.as_deref().map(|s| Box::new(super::types::WireSnapshot::from(s))),
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            molten_raft_core::model::Message::AppendEntries {
                term,
                leader_id,
                prev_log_index,
                prev_log_term,
                entries,
                leader_commit,
                config_epoch,
                fencing_epoch,
            } => Self::AppendEntries {
                term: *term,
                leader_id: leader_id.clone(),
                prev_log_index: *prev_log_index,
                prev_log_term: *prev_log_term,
                entries: entries.iter().map(super::types::WireEntry::from).collect(),
                leader_commit: *leader_commit,
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
            molten_raft_core::model::Message::InstallSnapshot {
                term,
                leader_id,
                snapshot,
                config_epoch,
                fencing_epoch,
            } => Self::InstallSnapshot {
                term: *term,
                leader_id: leader_id.clone(),
                snapshot: Box::new(super::types::WireSnapshot::from(snapshot.as_ref())),
                config_epoch: *config_epoch,
                fencing_epoch: *fencing_epoch,
            },
        }
    };
}

impl From<&molten_raft_core::model::Message> for super::types::WireMessage {
    fn from(message: &molten_raft_core::model::Message) -> Self {
        convert_outbound_variants!(
            message;
            RecoveryQuery { copy: [term, from_index, is_barrier, config_epoch, fencing_epoch], clone: [requester_id, round_ref] },
            RequestVote { copy: [term, last_log_index, last_log_term, config_epoch, fencing_epoch], clone: [candidate_id] },
            VoteResponse { copy: [term, granted, config_epoch, fencing_epoch], clone: [voter_id] },
            PreVote { copy: [term, last_log_index, last_log_term, config_epoch, fencing_epoch], clone: [candidate_id, round_ref] },
            PreVoteResponse { copy: [term, granted, config_epoch, fencing_epoch], clone: [voter_id, round_ref] },
            AppendResponse { copy: [term, success, request_prev_log_index, match_index, conflict_index, config_epoch, fencing_epoch], clone: [follower_id] },
            ReadProbe { copy: [term, required_index, config_epoch, fencing_epoch], clone: [leader_id, request_ref] },
            ReadAcknowledgement { copy: [term, config_epoch, fencing_epoch], clone: [follower_id, request_ref] },
            SnapshotResponse { copy: [term, snapshot_index, accepted, config_epoch, fencing_epoch], clone: [follower_id] },
            RebuildRequired { copy: [term, acknowledged_index, acknowledged_term, config_epoch, fencing_epoch], clone: [leader_id] },
            TimeoutNow { copy: [term, config_epoch, fencing_epoch], clone: [leader_id] },
        )
    }
}
