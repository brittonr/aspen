use super::*;

pub const RAFT_MESSAGE_ENVELOPE_SCHEMA: &str = "molten.fabric-consistency.raft-message-envelope.v1";
pub const RAFT_REPLICATED_ENTRY_SCHEMA: &str = "molten.fabric-consistency.raft-replicated-entry.v1";

pub(super) const ENVELOPE_ARITY: usize = 6;
pub(super) const ENTRY_ARITY: usize = 6;
pub(super) const REQUEST_VOTE_ARITY: usize = 6;
pub(super) const VOTE_RESPONSE_ARITY: usize = 5;
pub(super) const APPEND_ENTRIES_ARITY: usize = 8;
pub(super) const APPEND_RESPONSE_ARITY: usize = 8;
pub(super) const READ_PROBE_ARITY: usize = 6;
pub(super) const READ_ACKNOWLEDGEMENT_ARITY: usize = 5;
pub(super) const INSTALL_SNAPSHOT_ARITY: usize = 5;
pub(super) const SNAPSHOT_RESPONSE_ARITY: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaMessage {
    pub envelope_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

// r[impl molten.fabric_consistency.live_raft]
pub fn replica_message(envelope: &ReplicaMessageEnvelope) -> crate::failures::Result<ReplicaMessage> {
    validate_wire_envelope(envelope)?;
    let value = crate::codec::record("raft-message-envelope-v1", vec![
        crate::codec::string(RAFT_MESSAGE_ENVELOPE_SCHEMA),
        crate::codec::string(&envelope.group_binding_ref),
        crate::codec::u64_value(envelope.service_generation),
        crate::codec::string(&envelope.from),
        crate::codec::string(&envelope.to),
        message_value(&envelope.message)?,
    ]);
    let bytes = crate::codec::canonical_bytes(&value)?;
    let envelope_ref = crate::codec::content_ref_from_bytes(&bytes);
    Ok(ReplicaMessage {
        envelope_ref,
        value,
        bytes,
    })
}

// r[impl molten.fabric_consistency.live_raft]
pub fn parse_replica_message(bytes: &[u8]) -> crate::failures::Result<ReplicaMessageEnvelope> {
    let decoded = crate::codec::strict_canonical_decode(bytes)?;
    let fields = required_record(&decoded.value, "raft-message-envelope-v1", ENVELOPE_ARITY)?;
    let schema = required_string(&fields[0], "Raft envelope schema")?;
    if schema != RAFT_MESSAGE_ENVELOPE_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness("unsupported canonical Raft envelope schema"));
    }
    let envelope = ReplicaMessageEnvelope {
        group_binding_ref: required_string(&fields[1], "Raft group binding ref")?,
        service_generation: required_u64(&fields[2], "Raft service generation")?,
        from: required_string(&fields[3], "Raft message sender")?,
        to: required_string(&fields[4], "Raft message recipient")?,
        message: parse_message(&fields[5])?,
    };
    validate_wire_envelope(&envelope)?;
    Ok(envelope)
}

pub(super) fn message_value(message: &Message) -> crate::failures::Result<preserves::IOValue> {
    match message {
        message @ (Message::RequestVote { .. } | Message::VoteResponse { .. }) => vote_message_value(message),
        message @ (Message::PreVote { .. } | Message::PreVoteResponse { .. } | Message::TimeoutNow { .. }) => {
            pre_vote_message_value(message)
        }
        message @ (Message::AppendEntries { .. } | Message::AppendResponse { .. }) => append_message_value(message),
        message @ (Message::ReadProbe { .. } | Message::ReadAcknowledgement { .. }) => read_message_value(message),
        message @ (Message::InstallSnapshot { .. } | Message::SnapshotResponse { .. }) => {
            snapshot_message_value(message)
        }
        message
        @ (Message::RecoveryQuery { .. } | Message::RecoveryReport { .. } | Message::RebuildRequired { .. }) => {
            recovery_message_value(message)
        }
    }
}

pub(super) fn vote_message_value(message: &Message) -> crate::failures::Result<preserves::IOValue> {
    if let Message::RequestVote {
        term,
        candidate_id,
        last_log_index,
        last_log_term,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("request-vote", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(candidate_id),
            crate::codec::u64_value(*last_log_index),
            crate::codec::u64_value(*last_log_term),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else if let Message::VoteResponse {
        term,
        voter_id,
        granted,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("vote-response", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(voter_id),
            crate::codec::bool_value(crate::codec::BooleanAtom::from(*granted)),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else {
        Err(crate::failures::Failure::invalid_harness("vote encoding admitted a non-vote message"))
    }
}

pub(super) fn append_message_value(message: &Message) -> crate::failures::Result<preserves::IOValue> {
    if let Message::AppendEntries {
        term,
        leader_id,
        prev_log_index,
        prev_log_term,
        entries,
        leader_commit,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("append-entries", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(leader_id),
            crate::codec::u64_value(*prev_log_index),
            crate::codec::u64_value(*prev_log_term),
            crate::codec::sequence(entries.iter().map(entry_value).collect()),
            crate::codec::u64_value(*leader_commit),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else if let Message::AppendResponse {
        term,
        follower_id,
        success,
        request_prev_log_index,
        match_index,
        conflict_index,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("append-response", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(follower_id),
            crate::codec::bool_value(crate::codec::BooleanAtom::from(*success)),
            crate::codec::u64_value(*request_prev_log_index),
            crate::codec::u64_value(*match_index),
            crate::codec::u64_value(*conflict_index),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else {
        Err(crate::failures::Failure::invalid_harness("append encoding admitted a non-append message"))
    }
}

pub(super) fn read_message_value(message: &Message) -> crate::failures::Result<preserves::IOValue> {
    if let Message::ReadProbe {
        term,
        leader_id,
        request_ref,
        required_index,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("read-probe", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(leader_id),
            crate::codec::string(request_ref),
            crate::codec::u64_value(*required_index),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else if let Message::ReadAcknowledgement {
        term,
        follower_id,
        request_ref,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("read-acknowledgement", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(follower_id),
            crate::codec::string(request_ref),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else {
        Err(crate::failures::Failure::invalid_harness("read encoding admitted a non-read message"))
    }
}

pub(super) fn snapshot_message_value(message: &Message) -> crate::failures::Result<preserves::IOValue> {
    if let Message::InstallSnapshot {
        term,
        leader_id,
        snapshot,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("install-snapshot", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(leader_id),
            super::durability::snapshot_value(snapshot),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else if let Message::SnapshotResponse {
        term,
        follower_id,
        snapshot_index,
        accepted,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("snapshot-response", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(follower_id),
            crate::codec::u64_value(*snapshot_index),
            crate::codec::bool_value(crate::codec::BooleanAtom::from(*accepted)),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else {
        Err(crate::failures::Failure::invalid_harness("snapshot encoding admitted a non-snapshot message"))
    }
}

pub(in super::super) fn entry_value(entry: &ReplicatedEntry) -> preserves::IOValue {
    crate::codec::record("raft-replicated-entry-v1", vec![
        crate::codec::string(RAFT_REPLICATED_ENTRY_SCHEMA),
        crate::codec::u64_value(entry.index),
        crate::codec::u64_value(entry.term),
        crate::codec::string(&entry.request_ref),
        crate::codec::string(&entry.command_ref),
        crate::codec::string(&entry.command_schema_ref),
    ])
}

pub(super) fn parse_message(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<Message> {
    let message = if let Some(message) = parse_recovery_message(value)? {
        message
    } else if let Some(message) = parse_pre_vote_message(value)? {
        message
    } else if let Some(fields) = value.collect_simple_record("request-vote", Some(REQUEST_VOTE_ARITY)) {
        Message::RequestVote {
            term: required_u64(&fields[0], "Raft vote term")?,
            candidate_id: required_string(&fields[1], "Raft candidate id")?,
            last_log_index: required_u64(&fields[2], "Raft candidate last log index")?,
            last_log_term: required_u64(&fields[3], "Raft candidate last log term")?,
            config_epoch: required_u64(&fields[4], "Raft vote config epoch")?,
            fencing_epoch: required_u64(&fields[5], "Raft vote fencing epoch")?,
        }
    } else if let Some(fields) = value.collect_simple_record("vote-response", Some(VOTE_RESPONSE_ARITY)) {
        Message::VoteResponse {
            term: required_u64(&fields[0], "Raft vote response term")?,
            voter_id: required_string(&fields[1], "Raft voter id")?,
            granted: required_bool(&fields[2], "Raft vote decision")?,
            config_epoch: required_u64(&fields[3], "Raft vote response config epoch")?,
            fencing_epoch: required_u64(&fields[4], "Raft vote response fencing epoch")?,
        }
    } else if let Some(fields) = value.collect_simple_record("append-entries", Some(APPEND_ENTRIES_ARITY)) {
        let fields = fields.iter().collect::<Vec<_>>();
        parse_append_entries(&fields)?
    } else {
        parse_response_or_snapshot_message(value)?
    };
    debug_assert!(value.is_record());
    debug_assert!(REQUEST_VOTE_ARITY > 0);
    Ok(message)
}
