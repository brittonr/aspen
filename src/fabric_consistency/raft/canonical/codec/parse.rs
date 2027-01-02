use super::*;

/// Parses the append-response, read, and snapshot Raft message variants.
pub(super) fn parse_response_or_snapshot_message(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<Message> {
    let message = if let Some(fields) = value.collect_simple_record("append-response", Some(APPEND_RESPONSE_ARITY)) {
        Message::AppendResponse {
            term: required_u64(&fields[0], "Raft append response term")?,
            follower_id: required_string(&fields[1], "Raft append response follower")?,
            success: required_bool(&fields[2], "Raft append response decision")?,
            request_prev_log_index: required_u64(&fields[3], "Raft append response request prefix")?,
            match_index: required_u64(&fields[4], "Raft append response match index")?,
            conflict_index: required_u64(&fields[5], "Raft append response conflict index")?,
            config_epoch: required_u64(&fields[6], "Raft append response config epoch")?,
            fencing_epoch: required_u64(&fields[7], "Raft append response fencing epoch")?,
        }
    } else if let Some(fields) = value.collect_simple_record("read-probe", Some(READ_PROBE_ARITY)) {
        Message::ReadProbe {
            term: required_u64(&fields[0], "Raft read probe term")?,
            leader_id: required_string(&fields[1], "Raft read probe leader")?,
            request_ref: required_string(&fields[2], "Raft read probe request ref")?,
            required_index: required_u64(&fields[3], "Raft read probe required index")?,
            config_epoch: required_u64(&fields[4], "Raft read probe config epoch")?,
            fencing_epoch: required_u64(&fields[5], "Raft read probe fencing epoch")?,
        }
    } else if let Some(fields) = value.collect_simple_record("read-acknowledgement", Some(READ_ACKNOWLEDGEMENT_ARITY)) {
        Message::ReadAcknowledgement {
            term: required_u64(&fields[0], "Raft read acknowledgement term")?,
            follower_id: required_string(&fields[1], "Raft read acknowledgement follower")?,
            request_ref: required_string(&fields[2], "Raft read acknowledgement request ref")?,
            config_epoch: required_u64(&fields[3], "Raft read acknowledgement config epoch")?,
            fencing_epoch: required_u64(&fields[4], "Raft read acknowledgement fencing epoch")?,
        }
    } else if let Some(fields) = value.collect_simple_record("install-snapshot", Some(INSTALL_SNAPSHOT_ARITY)) {
        let snapshot_value: &preserves::IOValue = (&fields[2]).into();
        let snapshot_bytes = crate::codec::canonical_bytes(snapshot_value)?;
        Message::InstallSnapshot {
            term: required_u64(&fields[0], "Raft install snapshot term")?,
            leader_id: required_string(&fields[1], "Raft install snapshot leader")?,
            snapshot: Box::new(super::recovery::parse_snapshot(&snapshot_bytes)?),
            config_epoch: required_u64(&fields[3], "Raft install snapshot config epoch")?,
            fencing_epoch: required_u64(&fields[4], "Raft install snapshot fencing epoch")?,
        }
    } else if let Some(fields) = value.collect_simple_record("snapshot-response", Some(SNAPSHOT_RESPONSE_ARITY)) {
        Message::SnapshotResponse {
            term: required_u64(&fields[0], "Raft snapshot response term")?,
            follower_id: required_string(&fields[1], "Raft snapshot response follower")?,
            snapshot_index: required_u64(&fields[2], "Raft snapshot response index")?,
            accepted: required_bool(&fields[3], "Raft snapshot response decision")?,
            config_epoch: required_u64(&fields[4], "Raft snapshot response config epoch")?,
            fencing_epoch: required_u64(&fields[5], "Raft snapshot response fencing epoch")?,
        }
    } else {
        return Err(crate::failures::Failure::invalid_harness("unsupported canonical Raft message variant"));
    };
    debug_assert!(value.is_record());
    debug_assert!(APPEND_RESPONSE_ARITY > 0);
    Ok(message)
}

pub(super) fn parse_append_entries(
    fields: &[preserves::Value<preserves::IOValue>],
) -> crate::failures::Result<Message> {
    let sequence = fields[4]
        .collect_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("Raft append entries must be a sequence"))?;
    if sequence.len() > MAX_REPLICA_MESSAGE_ENTRIES {
        return Err(crate::failures::Failure::invalid_harness(
            "canonical Raft append entries exceed the message bound",
        ));
    }
    let entries = sequence.as_ref().as_slice().iter().map(parse_entry).collect::<crate::failures::Result<Vec<_>>>()?;
    debug_assert!(entries.len() <= MAX_REPLICA_MESSAGE_ENTRIES);
    debug_assert_eq!(fields.len(), APPEND_ENTRIES_ARITY);
    Ok(Message::AppendEntries {
        term: required_u64(&fields[0], "Raft append term")?,
        leader_id: required_string(&fields[1], "Raft append leader")?,
        prev_log_index: required_u64(&fields[2], "Raft append previous index")?,
        prev_log_term: required_u64(&fields[3], "Raft append previous term")?,
        entries,
        leader_commit: required_u64(&fields[5], "Raft append leader commit")?,
        config_epoch: required_u64(&fields[6], "Raft append config epoch")?,
        fencing_epoch: required_u64(&fields[7], "Raft append fencing epoch")?,
    })
}

pub(in super::super) fn parse_entry(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<ReplicatedEntry> {
    let fields = required_record(value, "raft-replicated-entry-v1", ENTRY_ARITY)?;
    if required_string(&fields[0], "Raft entry schema")? != RAFT_REPLICATED_ENTRY_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness("unsupported canonical Raft entry schema"));
    }
    Ok(ReplicatedEntry {
        index: required_u64(&fields[1], "Raft entry index")?,
        term: required_u64(&fields[2], "Raft entry term")?,
        request_ref: required_string(&fields[3], "Raft entry request ref")?,
        command_ref: required_string(&fields[4], "Raft entry command ref")?,
        command_schema_ref: required_string(&fields[5], "Raft entry command schema ref")?,
    })
}

pub(in super::super) fn required_record(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    arity: usize,
) -> crate::failures::Result<Vec<preserves::Value<preserves::IOValue>>> {
    let fields = value
        .collect_simple_record(label, Some(arity))
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected canonical {label} record")))?;
    Ok(fields.iter().collect())
}

pub(in super::super) fn required_string(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<String> {
    crate::codec::required_string_field(value, label)
}

pub(in super::super) fn required_u64(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<u64> {
    crate::codec::required_u64_field(value, label)
}

pub(in super::super) fn required_bool(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<bool> {
    value
        .as_boolean()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected bool for {label}")))
}
