use crate::adapters::*;

// r[impl molten.fabric_durability.redb_restore_profile_admission]
pub(in crate::adapters) fn load_state(
    database: &redb::Database,
    profile: &DurableStateProfile,
    descriptor: DurableNamespaceDescriptor,
) -> molten_node_host::error::Result<DurableState> {
    let mut state = DurableState::empty(descriptor);
    let read = database.begin_read().map_err(adapter_error)?;
    {
        let table = read.open_table(LOG_TABLE).map_err(adapter_error)?;
        let persisted_records = redb::ReadableTableMetadata::len(&table).map_err(adapter_error)?;
        if persisted_records > profile.max_log_records {
            return Err(adapter_validation_error("restore", &[DurabilityIssue::OperationLimitExceeded {
                actual: persisted_records,
                maximum: profile.max_log_records,
            }]));
        }
        for item in table.iter().map_err(adapter_error)? {
            let (sequence, bytes) = item.map_err(adapter_error)?;
            let (record, durable_bytes) = decode_log_record(LogRecordDecodeInput {
                sequence: sequence.value(),
                bytes: bytes.value(),
                profile,
                durable_bytes: state.durable_bytes,
                quota_bytes: state.descriptor.quota_bytes,
            })?;
            state.durable_bytes = durable_bytes;
            state.durable_log.push(record);
        }
    }
    {
        let table = read.open_table(ORDERED_TABLE).map_err(adapter_error)?;
        for item in table.iter().map_err(adapter_error)? {
            let (key, bytes) = item.map_err(adapter_error)?;
            insert_ordered_entry(&mut state, key.value(), bytes.value())?;
        }
    }
    {
        let table = read.open_table(SNAPSHOT_TABLE).map_err(adapter_error)?;
        for item in table.iter().map_err(adapter_error)? {
            let (snapshot_ref, bytes) = item.map_err(adapter_error)?;
            let snapshot = decode_snapshot(snapshot_ref.value(), bytes.value())?;
            state.snapshots.insert(snapshot.snapshot_ref.clone(), snapshot);
        }
    }
    {
        let table = read.open_table(EFFECT_TABLE).map_err(adapter_error)?;
        for item in table.iter().map_err(adapter_error)? {
            let (transaction_id, bytes) = item.map_err(adapter_error)?;
            let effect = decode_effect(transaction_id.value(), bytes.value())?;
            state.effects.insert(effect.transaction_id.clone(), effect);
        }
    }
    debug_assert!(state.buffered_log.is_empty());
    debug_assert!(u64::try_from(state.durable_log.len()).is_ok_and(|len| len <= profile.max_log_records));
    Ok(state)
}

fn insert_ordered_entry(state: &mut DurableState, key: &[u8], bytes: &[u8]) -> molten_node_host::error::Result<()> {
    let value = decode_versioned_value(bytes)?;
    state.durable_bytes = checked_adapter_add(ByteAddition {
        base_bytes: state.durable_bytes,
        added_bytes: byte_count(key.len())?,
    })?;
    state.durable_bytes = checked_adapter_add(ByteAddition {
        base_bytes: state.durable_bytes,
        added_bytes: byte_count(value.value.len())?,
    })?;
    state.ordered.insert(key.to_vec(), value);
    Ok(())
}

pub(in crate::adapters) fn persist_log(database: &redb::Database, records: &[LogRecord]) -> PersistenceAttempt {
    write_observed(database, |write| {
        let mut table = write.open_table(LOG_TABLE).map_err(adapter_error)?;
        for record in records {
            let bytes = encode_log_record(record)?;
            table.insert(record.sequence, bytes.as_slice()).map_err(adapter_error)?;
        }
        Ok(())
    })
}

pub(in crate::adapters) fn replace_log(database: &redb::Database, records: &[LogRecord]) -> PersistenceAttempt {
    write_observed(database, |write| {
        let mut table = write.open_table(LOG_TABLE).map_err(adapter_error)?;
        let keys = table
            .iter()
            .map_err(adapter_error)?
            .map(|item| item.map(|(key, _value)| key.value()).map_err(adapter_error))
            .collect::<molten_node_host::error::Result<Vec<_>>>()?;
        for key in keys {
            table.remove(key).map_err(adapter_error)?;
        }
        for record in records {
            let bytes = encode_log_record(record)?;
            table.insert(record.sequence, bytes.as_slice()).map_err(adapter_error)?;
        }
        Ok(())
    })
}

/// Remove every log record before `retain_from_sequence` in one transaction.
pub(in crate::adapters) fn remove_log_before(
    database: &redb::Database,
    retain_from_sequence: u64,
) -> PersistenceAttempt {
    write_observed(database, |write| {
        let mut table = write.open_table(LOG_TABLE).map_err(adapter_error)?;
        table
            .retain_in::<u64, _>(..retain_from_sequence, |_sequence, _value| false)
            .map_err(adapter_error)?;
        Ok(())
    })
}

/// Remove the metadata rows of retired snapshots in one transaction.
pub(in crate::adapters) fn remove_snapshot_metadata(
    database: &redb::Database,
    retired: &[SnapshotRecord],
) -> PersistenceAttempt {
    write_observed(database, |write| {
        let mut table = write.open_table(SNAPSHOT_TABLE).map_err(adapter_error)?;
        for snapshot in retired {
            table.remove(snapshot.snapshot_ref.as_str()).map_err(adapter_error)?;
        }
        Ok(())
    })
}

pub(in crate::adapters) fn persist_ordered_batch(
    database: &redb::Database,
    request: &AtomicBatchRequest,
    next: &DurableState,
) -> PersistenceAttempt {
    write_observed(database, |write| {
        let mut table = write.open_table(ORDERED_TABLE).map_err(adapter_error)?;
        for mutation in &request.mutations {
            match mutation {
                OrderedMutation::Put { key, .. } => {
                    let value = next.ordered.get(key).ok_or_else(|| {
                        molten_node_host::error::Failure::invalid_harness("admitted ordered mutation produced no value")
                    })?;
                    let bytes = encode_versioned_value(value)?;
                    table.insert(key.as_slice(), bytes.as_slice()).map_err(adapter_error)?;
                }
                OrderedMutation::Delete { key, .. } => {
                    table.remove(key.as_slice()).map_err(adapter_error)?;
                }
            }
        }
        Ok(())
    })
}

/// Commit the metadata of a snapshot whose payload is already published.
pub(in crate::adapters) fn persist_snapshot_metadata(
    database: &redb::Database,
    request: &SnapshotRequest,
    next: &DurableState,
) -> PersistenceAttempt {
    write_observed(database, |write| {
        let snapshot = next.snapshots.get(&request.snapshot_ref).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("admitted snapshot transition produced no snapshot")
        })?;
        let encoded = encode_snapshot(snapshot)?;
        let mut table = write.open_table(SNAPSHOT_TABLE).map_err(adapter_error)?;
        table.insert(request.snapshot_ref.as_str(), encoded.as_slice()).map_err(adapter_error)?;
        Ok(())
    })
}

pub(in crate::adapters) fn persist_effect(
    database: &redb::Database,
    command: &EffectTransactionCommand,
    next: &DurableState,
) -> PersistenceAttempt {
    write_observed(database, |write| {
        let transaction_id = effect_transaction_id(command);
        let effect = next.effects.get(transaction_id).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("admitted effect transition produced no effect state")
        })?;
        let encoded = encode_effect(effect)?;
        let mut table = write.open_table(EFFECT_TABLE).map_err(adapter_error)?;
        table.insert(transaction_id, encoded.as_slice()).map_err(adapter_error)?;
        Ok(())
    })
}

fn effect_transaction_id(command: &EffectTransactionCommand) -> &str {
    match command {
        EffectTransactionCommand::Reserve { transaction_id, .. }
        | EffectTransactionCommand::Commit { transaction_id, .. }
        | EffectTransactionCommand::Abort { transaction_id, .. }
        | EffectTransactionCommand::Expire { transaction_id, .. }
        | EffectTransactionCommand::MarkUncertain { transaction_id, .. }
        | EffectTransactionCommand::Reconcile { transaction_id, .. } => transaction_id,
    }
}
