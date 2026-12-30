//! Capability-rooted durable WAL intent records and read-only verification for `classify-v2`.
//!
//! Every durable WAL intent carries a canonical BLAKE3 checksum over its body and binds the
//! interrupted run's startup receipt ref. Cleanly committed local intents (node metadata, Raft
//! log/hard-state, local dataspace checkpoints) are reconcilable; persisted pre-effect external
//! intents lacking a terminal completion receipt are projected strictly as `Uncertain` without
//! silent replay; any corruption, truncation, checksum mismatch, or startup mismatch fails closed.

// r[impl molten.node.unclean_run_classification_v2]

const WAL_INTENT_RECORD_LABEL: &str = "node-wal-intent-v1";
const WAL_INTENT_FIELD_COUNT: usize = 8;
const WAL_INTENT_SUBDIR: &str = "wal-intents";

/// Durable subsystem domain owned by a continuous-daemon WAL intent record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalIntentDomain {
    NodeMetadata,
    RaftLogHardState,
    LocalDataspaceCheckpoint,
    ExternalEffect,
}

impl WalIntentDomain {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NodeMetadata => "node-metadata",
            Self::RaftLogHardState => "raft-log-hard-state",
            Self::LocalDataspaceCheckpoint => "local-dataspace-checkpoint",
            Self::ExternalEffect => "external-effect",
        }
    }

    pub fn parse(raw: &str) -> crate::failures::Result<Self> {
        match raw {
            "node-metadata" => Ok(Self::NodeMetadata),
            "raft-log-hard-state" => Ok(Self::RaftLogHardState),
            "local-dataspace-checkpoint" => Ok(Self::LocalDataspaceCheckpoint),
            "external-effect" => Ok(Self::ExternalEffect),
            other => Err(crate::failures::Failure::invalid_harness(format!("unknown WAL intent domain `{other}`"))),
        }
    }

    #[must_use]
    pub const fn is_local_reconcilable(self) -> bool {
        !matches!(self, Self::ExternalEffect)
    }
}

/// Lifecycle state of one durable WAL intent record at crash time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalIntentState {
    CommittedLocal,
    PreEffectPending,
    CompletedExternal,
}

impl WalIntentState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CommittedLocal => "committed-local",
            Self::PreEffectPending => "pre-effect-pending",
            Self::CompletedExternal => "completed-external",
        }
    }

    pub fn parse(raw: &str) -> crate::failures::Result<Self> {
        match raw {
            "committed-local" => Ok(Self::CommittedLocal),
            "pre-effect-pending" => Ok(Self::PreEffectPending),
            "completed-external" => Ok(Self::CompletedExternal),
            other => Err(crate::failures::Failure::invalid_harness(format!("unknown WAL intent state `{other}`"))),
        }
    }
}

/// Input specification for writing one durable WAL intent record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalIntentRecord {
    pub intent_id: String,
    pub domain: WalIntentDomain,
    pub state: WalIntentState,
    pub startup_receipt_ref: String,
    pub payload_ref: String,
    pub completion_receipt_ref: Option<String>,
}

/// Result of read-only WAL reconciliation over the state root under `classify-v2`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WalReconciliationOutcome {
    pub evidence_refs: Vec<String>,
    pub reconciled_intent_refs: Vec<String>,
    pub completed_external_refs: Vec<String>,
    pub uncertain_effects: Vec<super::super::records::crashes::UncertainExternalEffectProjection>,
}

/// Fail-closed WAL verification error mapping directly to `molten_playback::quarantine`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct WalQuarantineFailure {
    pub(in super::super) reason: molten_playback::quarantine::WalQuarantineReason,
    pub(in super::super) detail: String,
    pub(in super::super) failed_record_id: Option<String>,
}

/// Encodes one [`WalIntentRecord`] with its canonical BLAKE3 body checksum.
pub fn wal_intent_value(intent: &WalIntentRecord) -> crate::failures::Result<preserves::IOValue> {
    validate_intent_invariants(intent)?;
    let checksum = wal_intent_body_checksum(intent)?;
    Ok(crate::codec::record(WAL_INTENT_RECORD_LABEL, vec![
        crate::codec::string(super::super::vocabulary::settings::NODE_WAL_INTENT_SCHEMA_V1),
        crate::codec::record("intent-id", vec![crate::codec::string(&intent.intent_id)]),
        crate::codec::record("domain", vec![crate::codec::string(intent.domain.as_str())]),
        crate::codec::record("state", vec![crate::codec::string(intent.state.as_str())]),
        crate::codec::record("startup", vec![crate::codec::string(&intent.startup_receipt_ref)]),
        crate::codec::record("payload-ref", vec![crate::codec::string(&intent.payload_ref)]),
        crate::codec::record("completion-receipt-ref", vec![super::super::records::fields::optional_string(
            intent.completion_receipt_ref.as_deref(),
        )]),
        crate::codec::record("checksum", vec![crate::codec::string(&checksum)]),
    ]))
}

/// Atomically persists one checksummed WAL intent under `control/service/wal-intents/`.
pub fn write_wal_intent_with_root(
    root: &crate::node_state::DirectoryRoot,
    intent: &WalIntentRecord,
) -> crate::failures::Result<String> {
    let value = wal_intent_value(intent)?;
    let intent_ref = crate::codec::canonical_hash(&value)?;
    let path = super::super::store::paths::node_leaf_path(
        super::super::vocabulary::settings::CONTROL_SERVICE_WAL_INTENTS_DIR,
        &format!("{}.wal-intent.preserves", intent.intent_id),
    )?;
    super::super::store::storage::publish_preserves(root, &path, &value)?;
    Ok(intent_ref)
}

/// Gathers and verifies every durable WAL intent and optional Redb WAL store strictly read-only.
pub(in super::super) fn reconcile_wal_intents_with_root(
    root: &crate::node_state::DirectoryRoot,
    expected_startup_ref: &str,
) -> std::result::Result<WalReconciliationOutcome, WalQuarantineFailure> {
    verify_optional_redb_wal(root)?;
    let Some(service_scope) = root
        .existing_namespace(crate::node_state::NamespaceKind::ControlService)
        .map_err(|err| corrupt(format!("control/service namespace unreadable: {err}"), None))?
    else {
        return Ok(WalReconciliationOutcome::default());
    };
    let subdir_rel = crate::node_state::RelativePath::parse(WAL_INTENT_SUBDIR)
        .map_err(|err| corrupt(format!("invalid WAL subdir path: {err}"), None))?;
    let Some(wal_scope) = service_scope
        .existing_subdir(&subdir_rel)
        .map_err(|err| corrupt(format!("WAL intent directory unreadable: {err}"), None))?
    else {
        return Ok(WalReconciliationOutcome::default());
    };
    let mut entries = wal_scope
        .list_entries()
        .map_err(|err| corrupt(format!("WAL intent directory listing failed: {err}"), None))?;
    entries.sort_by(|left, right| left.name.cmp(&right.name));
    if entries.len() > super::super::vocabulary::settings::MAX_WAL_INTENT_RECORDS {
        return Err(corrupt(
            format!(
                "WAL intent record count {} exceeds bound {}",
                entries.len(),
                super::super::vocabulary::settings::MAX_WAL_INTENT_RECORDS
            ),
            None,
        ));
    }

    let mut outcome = WalReconciliationOutcome::default();
    for entry in entries {
        if entry.kind != crate::node_state::EntryKind::RegularFile {
            return Err(corrupt(
                format!("unexpected non-regular entry `{}` inside WAL intent directory", entry.name),
                Some(entry.name),
            ));
        }
        let bytes = wal_scope.read_entry(&entry, crate::node_state::MAX_NODE_STATE_FILE_BYTES).map_err(|err| {
            corrupt(format!("WAL intent `{}` unreadable: {err}", entry.name), Some(entry.name.clone()))
        })?;
        let value = super::super::store::storage::decode_preserves(&entry.name, bytes).map_err(|err| {
            corrupt(format!("WAL intent `{}` truncated or corrupt: {err}", entry.name), Some(entry.name.clone()))
        })?;
        let (intent, intent_ref) = verify_wal_intent_value(&value, &entry.name)?;
        if intent.startup_receipt_ref != expected_startup_ref {
            return Err(WalQuarantineFailure {
                reason: molten_playback::quarantine::WalQuarantineReason::StartupBindingMismatch,
                detail: format!(
                    "WAL intent `{}` binds startup {} instead of {}",
                    intent.intent_id, intent.startup_receipt_ref, expected_startup_ref
                ),
                failed_record_id: Some(intent.intent_id),
            });
        }
        outcome.evidence_refs.push(intent_ref.clone());
        match intent.state {
            WalIntentState::CommittedLocal => outcome.reconciled_intent_refs.push(intent_ref),
            WalIntentState::PreEffectPending => {
                outcome.uncertain_effects.push(super::super::records::crashes::UncertainExternalEffectProjection {
                    intent_id: intent.intent_id,
                    intent_ref,
                    payload_ref: intent.payload_ref,
                    outcome: "Uncertain".to_owned(),
                });
            }
            WalIntentState::CompletedExternal => outcome.completed_external_refs.push(intent_ref),
        }
    }
    Ok(outcome)
}

fn verify_optional_redb_wal(root: &crate::node_state::DirectoryRoot) -> std::result::Result<(), WalQuarantineFailure> {
    let redb_path = super::super::store::storage::fixed_node_path(
        super::super::vocabulary::settings::CONTROL_SERVICE_WAL_REDB_FILE,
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
    Ok(())
}

fn verify_wal_intent_value(
    value: &preserves::IOValue,
    entry_name: &str,
) -> std::result::Result<(WalIntentRecord, String), WalQuarantineFailure> {
    let (intent, stored_checksum, intent_ref) = parse_wal_intent_fields(value)
        .map_err(|err| corrupt(format!("WAL intent `{entry_name}` invalid: {err}"), Some(entry_name.to_owned())))?;
    let expected_checksum = wal_intent_body_checksum(&intent).map_err(|err| {
        corrupt(format!("WAL intent `{}` checksum error: {err}", intent.intent_id), Some(intent.intent_id.clone()))
    })?;
    if stored_checksum != expected_checksum {
        return Err(WalQuarantineFailure {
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

fn parse_wal_intent_fields(value: &preserves::IOValue) -> crate::failures::Result<(WalIntentRecord, String, String)> {
    let intent_ref = crate::codec::canonical_hash(value)?;
    let fields = value
        .collect_simple_record(WAL_INTENT_RECORD_LABEL, Some(WAL_INTENT_FIELD_COUNT))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <node-wal-intent-v1 ...>"))?;
    super::super::records::guards::require_schema(
        &fields[0],
        super::super::vocabulary::settings::NODE_WAL_INTENT_SCHEMA_V1,
        "node WAL intent",
    )?;
    let intent = WalIntentRecord {
        intent_id: super::super::records::fields::record_string(&fields[1], "intent-id")?,
        domain: WalIntentDomain::parse(&super::super::records::fields::record_string(&fields[2], "domain")?)?,
        state: WalIntentState::parse(&super::super::records::fields::record_string(&fields[3], "state")?)?,
        startup_receipt_ref: super::super::records::fields::record_string(&fields[4], "startup")?,
        payload_ref: super::super::records::fields::record_string(&fields[5], "payload-ref")?,
        completion_receipt_ref: super::super::records::fields::record_optional_string(
            &fields[6],
            "completion-receipt-ref",
        )?,
    };
    let stored_checksum = super::super::records::fields::record_string(&fields[7], "checksum")?;
    validate_intent_invariants(&intent)?;
    Ok((intent, stored_checksum, intent_ref))
}

fn validate_intent_invariants(intent: &WalIntentRecord) -> crate::failures::Result<()> {
    if intent.intent_id.trim().is_empty()
        || !intent.intent_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(crate::failures::Failure::invalid_harness("WAL intent id must be non-empty ASCII [A-Za-z0-9_-]"));
    }
    super::super::records::guards::validate_ingress_ref(&intent.startup_receipt_ref, "WAL intent startup")?;
    super::super::records::guards::validate_ingress_ref(&intent.payload_ref, "WAL intent payload")?;
    if let Some(completion) = intent.completion_receipt_ref.as_deref() {
        super::super::records::guards::validate_ingress_ref(completion, "WAL intent completion receipt")?;
    }
    match (intent.domain.is_local_reconcilable(), intent.state, intent.completion_receipt_ref.is_some()) {
        (true, WalIntentState::CommittedLocal, false)
        | (false, WalIntentState::PreEffectPending, false)
        | (false, WalIntentState::CompletedExternal, true) => Ok(()),
        _ => Err(crate::failures::Failure::invalid_harness(format!(
            "inconsistent WAL intent domain `{}` state `{}` completion_present={}",
            intent.domain.as_str(),
            intent.state.as_str(),
            intent.completion_receipt_ref.is_some()
        ))),
    }
}

fn wal_intent_body_checksum(intent: &WalIntentRecord) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("node-wal-intent-body-v1", vec![
        crate::codec::string(&intent.intent_id),
        crate::codec::string(intent.domain.as_str()),
        crate::codec::string(intent.state.as_str()),
        crate::codec::string(&intent.startup_receipt_ref),
        crate::codec::string(&intent.payload_ref),
        super::super::records::fields::optional_string(intent.completion_receipt_ref.as_deref()),
    ]))
}

fn corrupt(detail: String, failed_record_id: Option<String>) -> WalQuarantineFailure {
    WalQuarantineFailure {
        reason: molten_playback::quarantine::WalQuarantineReason::CorruptOrTruncatedWalFrame,
        detail,
        failed_record_id,
    }
}
