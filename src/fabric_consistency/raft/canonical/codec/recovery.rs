use super::*;

pub(crate) fn entry_identity_ref(entry: &ReplicatedEntry) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&entry_value(entry))
}

/// Identifies the stable recovery corpus, independently of retry and rejoin state.
pub(crate) fn recovery_corpus_ref(
    corpus: &molten_raft_core::identity::RecoveryCorpus<'_>,
) -> crate::failures::Result<String> {
    if corpus.log.len() > MAX_REPLICA_LOG_ENTRIES {
        return Err(crate::failures::Failure::invalid_harness("recovery observation log exceeds the bound"));
    }
    let snapshot = corpus.snapshot.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |snapshot| crate::codec::record("some", vec![crate::codec::string(&snapshot.snapshot_ref)]),
    );
    crate::codec::canonical_hash(&crate::codec::record("raft-recovery-observation-v1", vec![
        crate::codec::u64_value(corpus.term),
        crate::codec::u64_value(corpus.commit_index),
        snapshot,
        crate::codec::sequence(corpus.log.iter().map(entry_value).collect()),
    ]))
}

pub(super) fn recovery_message_value(message: &Message) -> crate::failures::Result<preserves::IOValue> {
    if let Message::RecoveryQuery {
        term,
        requester_id,
        round_ref,
        from_index,
        is_barrier,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("recovery-query", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(requester_id),
            crate::codec::string(round_ref),
            crate::codec::u64_value(*from_index),
            crate::codec::bool_value(crate::codec::BooleanAtom::from(*is_barrier)),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else if let Message::RecoveryReport {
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
    } = message
    {
        Ok(crate::codec::record("recovery-report", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(peer_id),
            crate::codec::string(round_ref),
            crate::codec::string(observation_ref),
            crate::codec::u64_value(*from_index),
            crate::codec::u64_value(*last_log_index),
            crate::codec::u64_value(*commit_index),
            crate::codec::sequence(entries.iter().map(entry_value).collect()),
            snapshot.as_deref().map_or_else(
                || crate::codec::record("none", Vec::new()),
                |snapshot| crate::codec::record("some", vec![super::durability::snapshot_value(snapshot)]),
            ),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else if let Message::RebuildRequired {
        term,
        leader_id,
        acknowledged_index,
        acknowledged_term,
        config_epoch,
        fencing_epoch,
    } = message
    {
        Ok(crate::codec::record("rebuild-required", vec![
            crate::codec::u64_value(*term),
            crate::codec::string(leader_id),
            crate::codec::u64_value(*acknowledged_index),
            crate::codec::u64_value(*acknowledged_term),
            crate::codec::u64_value(*config_epoch),
            crate::codec::u64_value(*fencing_epoch),
        ]))
    } else {
        Err(crate::failures::Failure::invalid_harness("recovery encoding admitted a non-recovery message"))
    }
}

pub(super) fn parse_recovery_message(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<Option<Message>> {
    let parsed = if let Some(fields) = value.collect_simple_record("recovery-query", Some(7)) {
        Some(Message::RecoveryQuery {
            term: required_u64(&fields[0], "Raft recovery query term")?,
            requester_id: required_string(&fields[1], "Raft recovery requester")?,
            round_ref: required_string(&fields[2], "Raft recovery round")?,
            from_index: required_u64(&fields[3], "Raft recovery start index")?,
            is_barrier: required_bool(&fields[4], "Raft recovery barrier flag")?,
            config_epoch: required_u64(&fields[5], "Raft recovery config epoch")?,
            fencing_epoch: required_u64(&fields[6], "Raft recovery fencing epoch")?,
        })
    } else if let Some(fields) = value.collect_simple_record("recovery-report", Some(11)) {
        let sequence = fields[7]
            .collect_sequence()
            .ok_or_else(|| crate::failures::Failure::invalid_harness("Raft recovery entries must be a sequence"))?;
        if sequence.len() > MAX_REPLICA_MESSAGE_ENTRIES {
            return Err(crate::failures::Failure::invalid_harness("Raft recovery entries exceed the message bound"));
        }
        let entries =
            sequence.as_ref().as_slice().iter().map(parse_entry).collect::<crate::failures::Result<Vec<_>>>()?;
        let snapshot = if fields[8].collect_simple_record("none", Some(0)).is_some() {
            None
        } else {
            let snapshot_fields = required_record(&fields[8], "some", 1)?;
            let value: &preserves::IOValue = (&snapshot_fields[0]).into();
            Some(Box::new(super::recovery::parse_snapshot(&crate::codec::canonical_bytes(value)?)?))
        };
        Some(Message::RecoveryReport {
            term: required_u64(&fields[0], "Raft recovery report term")?,
            peer_id: required_string(&fields[1], "Raft recovery peer")?,
            round_ref: required_string(&fields[2], "Raft recovery round")?,
            observation_ref: required_string(&fields[3], "Raft recovery observation")?,
            from_index: required_u64(&fields[4], "Raft recovery start index")?,
            last_log_index: required_u64(&fields[5], "Raft recovery last index")?,
            commit_index: required_u64(&fields[6], "Raft recovery commit index")?,
            entries,
            snapshot,
            config_epoch: required_u64(&fields[9], "Raft recovery config epoch")?,
            fencing_epoch: required_u64(&fields[10], "Raft recovery fencing epoch")?,
        })
    } else if let Some(fields) = value.collect_simple_record("rebuild-required", Some(6)) {
        Some(Message::RebuildRequired {
            term: required_u64(&fields[0], "Raft rebuild notice term")?,
            leader_id: required_string(&fields[1], "Raft rebuild notice leader")?,
            acknowledged_index: required_u64(&fields[2], "Raft rebuild notice acknowledged index")?,
            acknowledged_term: required_u64(&fields[3], "Raft rebuild notice acknowledged term")?,
            config_epoch: required_u64(&fields[4], "Raft rebuild notice config epoch")?,
            fencing_epoch: required_u64(&fields[5], "Raft rebuild notice fencing epoch")?,
        })
    } else {
        None
    };
    debug_assert!(parsed.is_none() || value.is_record());
    debug_assert!(MAX_REPLICA_MESSAGE_ENTRIES > 0);
    Ok(parsed)
}
