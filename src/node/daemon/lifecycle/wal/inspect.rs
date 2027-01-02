//! Read-only WAL directory, Redb store, and intent-record validation for `classify-v2`.

const WAL_INTENT_RECORD_LABEL: &str = "node-wal-intent-v1";
const WAL_INTENT_FIELD_COUNT: usize = 8;
const WAL_INTENT_SUBDIR: &str = "wal-intents";

pub(super) fn list_wal_intent_entries(
    root: &crate::node_state::DirectoryRoot,
) -> std::result::Result<Option<(crate::node_state::Scope, Vec<crate::node_state::Entry>)>, super::WalQuarantineFailure>
{
    let Some(service_scope) = root
        .existing_namespace(crate::node_state::NamespaceKind::ControlService)
        .map_err(|err| corrupt(format!("control/service namespace unreadable: {err}"), None))?
    else {
        return Ok(None);
    };
    let subdir_rel = crate::node_state::RelativePath::parse(WAL_INTENT_SUBDIR)
        .map_err(|err| corrupt(format!("invalid WAL subdir path: {err}"), None))?;
    let Some(wal_scope) = service_scope
        .existing_subdir(&subdir_rel)
        .map_err(|err| corrupt(format!("WAL intent directory unreadable: {err}"), None))?
    else {
        return Ok(None);
    };
    let mut entries = wal_scope
        .list_entries()
        .map_err(|err| corrupt(format!("WAL intent directory listing failed: {err}"), None))?;
    entries.sort_by(|left, right| left.name.cmp(&right.name));
    if entries.len() > super::super::super::vocabulary::settings::MAX_WAL_INTENT_RECORDS {
        return Err(corrupt(
            format!(
                "WAL intent record count {} exceeds bound {}",
                entries.len(),
                super::super::super::vocabulary::settings::MAX_WAL_INTENT_RECORDS
            ),
            None,
        ));
    }
    debug_assert!(entries.len() <= super::super::super::vocabulary::settings::MAX_WAL_INTENT_RECORDS);
    debug_assert!(entries.windows(2).all(|pair| pair[0].name <= pair[1].name));
    Ok(Some((wal_scope, entries)))
}

pub(super) fn apply_wal_intent_entry(
    wal_scope: &crate::node_state::Scope,
    entry: crate::node_state::Entry,
    expected_startup_ref: &str,
    outcome: &mut super::WalReconciliationOutcome,
) -> std::result::Result<(), super::WalQuarantineFailure> {
    if entry.kind != crate::node_state::EntryKind::RegularFile {
        return Err(corrupt(
            format!("unexpected non-regular entry `{}` inside WAL intent directory", entry.name),
            Some(entry.name),
        ));
    }
    let bytes = wal_scope
        .read_entry(&entry, crate::node_state::MAX_NODE_STATE_FILE_BYTES)
        .map_err(|err| corrupt(format!("WAL intent `{}` unreadable: {err}", entry.name), Some(entry.name.clone())))?;
    let value = super::super::super::store::storage::decode_preserves(&entry.name, bytes).map_err(|err| {
        corrupt(format!("WAL intent `{}` truncated or corrupt: {err}", entry.name), Some(entry.name.clone()))
    })?;
    let (intent, intent_ref) = verify_wal_intent_value(&value, &entry.name)?;
    if intent.startup_receipt_ref != expected_startup_ref {
        return Err(super::WalQuarantineFailure {
            reason: molten_playback::quarantine::WalQuarantineReason::StartupBindingMismatch,
            detail: format!(
                "WAL intent `{}` binds startup {} instead of {}",
                intent.intent_id, intent.startup_receipt_ref, expected_startup_ref
            ),
            failed_record_id: Some(intent.intent_id),
        });
    }
    debug_assert_eq!(intent.startup_receipt_ref, expected_startup_ref);
    debug_assert!(!intent_ref.is_empty());
    outcome.evidence_refs.push(intent_ref.clone());
    match intent.state {
        super::WalIntentState::CommittedLocal => outcome.reconciled_intent_refs.push(intent_ref),
        super::WalIntentState::PreEffectPending => {
            outcome
                .uncertain_effects
                .push(super::super::super::records::crashes::UncertainExternalEffectProjection {
                    intent_id: intent.intent_id,
                    intent_ref,
                    payload_ref: intent.payload_ref,
                    outcome: "Uncertain".to_owned(),
                });
        }
        super::WalIntentState::CompletedExternal => outcome.completed_external_refs.push(intent_ref),
    }
    Ok(())
}

pub(super) fn verify_optional_redb_wal(
    root: &crate::node_state::DirectoryRoot,
) -> std::result::Result<(), super::WalQuarantineFailure> {
    let redb_path = super::super::super::store::storage::fixed_node_path(
        super::super::super::vocabulary::settings::CONTROL_SERVICE_WAL_REDB_FILE,
    )
    .map_err(|err| corrupt(format!("invalid Redb WAL path: {err}"), None))?;
    if !root.try_exists(&redb_path).map_err(|err| corrupt(format!("Redb WAL probe failed: {err}"), None))? {
        return Ok(());
    }
    let bytes = root
        .read(&redb_path, crate::node_state::MAX_NODE_STATE_FILE_BYTES)
        .map_err(|err| corrupt(format!("Redb WAL file read failed: {err}"), Some("wal.redb".to_owned())))?;
    if bytes.is_empty() {
        return Err(corrupt("Redb WAL store corrupt or truncated: empty file".to_owned(), Some("wal.redb".to_owned())));
    }
    let backend = redb::backends::InMemoryBackend::new();
    redb::StorageBackend::set_len(&backend, bytes.len() as u64)
        .map_err(|err| corrupt(format!("Redb WAL buffer resize failed: {err}"), Some("wal.redb".to_owned())))?;
    redb::StorageBackend::write(&backend, 0, &bytes)
        .map_err(|err| corrupt(format!("Redb WAL buffer copy failed: {err}"), Some("wal.redb".to_owned())))?;
    let _database = redb::Database::builder()
        .create_with_backend(backend)
        .map_err(|err| corrupt(format!("Redb WAL store corrupt or truncated: {err}"), Some("wal.redb".to_owned())))?;
    debug_assert!(!bytes.is_empty());
    debug_assert!(bytes.len() as u64 <= crate::node_state::MAX_NODE_STATE_FILE_BYTES);
    Ok(())
}

fn verify_wal_intent_value(
    value: &preserves::IOValue,
    entry_name: &str,
) -> std::result::Result<(super::WalIntentRecord, String), super::WalQuarantineFailure> {
    let (intent, stored_checksum, intent_ref) = parse_wal_intent_fields(value)
        .map_err(|err| corrupt(format!("WAL intent `{entry_name}` invalid: {err}"), Some(entry_name.to_owned())))?;
    let expected_checksum = wal_intent_body_checksum(&intent).map_err(|err| {
        corrupt(format!("WAL intent `{}` checksum error: {err}", intent.intent_id), Some(intent.intent_id.clone()))
    })?;
    if stored_checksum != expected_checksum {
        return Err(super::WalQuarantineFailure {
            reason: molten_playback::quarantine::WalQuarantineReason::ChecksumMismatch,
            detail: format!(
                "WAL intent `{}` checksum mismatch (stored {stored_checksum}, expected {expected_checksum})",
                intent.intent_id
            ),
            failed_record_id: Some(intent.intent_id),
        });
    }
    Ok((intent, intent_ref))
}

fn parse_wal_intent_fields(
    value: &preserves::IOValue,
) -> crate::failures::Result<(super::WalIntentRecord, String, String)> {
    let intent_ref = crate::codec::canonical_hash(value)?;
    let fields = value
        .collect_simple_record(WAL_INTENT_RECORD_LABEL, Some(WAL_INTENT_FIELD_COUNT))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <node-wal-intent-v1 ...>"))?;
    super::super::super::records::guards::require_schema(
        &fields[0],
        super::super::super::vocabulary::settings::NODE_WAL_INTENT_SCHEMA_V1,
        crate::codec::FieldLabel("node WAL intent"),
    )?;
    let intent = super::WalIntentRecord {
        intent_id: super::super::super::records::fields::record_string(&fields[1], "intent-id")?,
        domain: super::WalIntentDomain::parse(&super::super::super::records::fields::record_string(
            &fields[2], "domain",
        )?)?,
        state: super::WalIntentState::parse(&super::super::super::records::fields::record_string(
            &fields[3], "state",
        )?)?,
        startup_receipt_ref: super::super::super::records::fields::record_string(&fields[4], "startup")?,
        payload_ref: super::super::super::records::fields::record_string(&fields[5], "payload-ref")?,
        completion_receipt_ref: super::super::super::records::fields::record_optional_string(
            &fields[6],
            "completion-receipt-ref",
        )?,
    };
    let stored_checksum = super::super::super::records::fields::record_string(&fields[7], "checksum")?;
    validate_intent_invariants(&intent)?;
    debug_assert_eq!(fields.fields_iter().count(), WAL_INTENT_FIELD_COUNT);
    debug_assert!(!intent_ref.is_empty());
    Ok((intent, stored_checksum, intent_ref))
}

pub(super) fn validate_intent_invariants(intent: &super::WalIntentRecord) -> crate::failures::Result<()> {
    if intent.intent_id.trim().is_empty()
        || !intent.intent_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(crate::failures::Failure::invalid_harness("WAL intent id must be non-empty ASCII [A-Za-z0-9_-]"));
    }
    super::super::super::records::guards::validate_ingress_ref(
        &intent.startup_receipt_ref,
        crate::codec::FieldLabel("WAL intent startup"),
    )?;
    super::super::super::records::guards::validate_ingress_ref(
        &intent.payload_ref,
        crate::codec::FieldLabel("WAL intent payload"),
    )?;
    if let Some(completion) = intent.completion_receipt_ref.as_deref() {
        super::super::super::records::guards::validate_ingress_ref(
            completion,
            crate::codec::FieldLabel("WAL intent completion receipt"),
        )?;
    }
    debug_assert!(!intent.intent_id.trim().is_empty());
    debug_assert!(!intent.startup_receipt_ref.is_empty());
    match (intent.domain.is_local_reconcilable(), intent.state, intent.completion_receipt_ref.is_some()) {
        (true, super::WalIntentState::CommittedLocal, false)
        | (false, super::WalIntentState::PreEffectPending, false)
        | (false, super::WalIntentState::CompletedExternal, true) => Ok(()),
        _ => Err(crate::failures::Failure::invalid_harness(format!(
            "inconsistent WAL intent domain `{}` state `{}` completion_present={}",
            intent.domain.as_str(),
            intent.state.as_str(),
            intent.completion_receipt_ref.is_some()
        ))),
    }
}

pub(super) fn wal_intent_body_checksum(intent: &super::WalIntentRecord) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("node-wal-intent-body-v1", vec![
        crate::codec::string(&intent.intent_id),
        crate::codec::string(intent.domain.as_str()),
        crate::codec::string(intent.state.as_str()),
        crate::codec::string(&intent.startup_receipt_ref),
        crate::codec::string(&intent.payload_ref),
        super::super::super::records::fields::optional_string(intent.completion_receipt_ref.as_deref()),
    ]))
}

fn corrupt(detail: String, failed_record_id: Option<String>) -> super::WalQuarantineFailure {
    super::WalQuarantineFailure {
        reason: molten_playback::quarantine::WalQuarantineReason::CorruptOrTruncatedWalFrame,
        detail,
        failed_record_id,
    }
}
