use super::*;

const STORE_PUBLICATIONS: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("delivery_publication_intents_v1");
const STORE_PUBLICATION_HEALTH: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("delivery_publication_health_v1");
const PUBLICATION_HEALTH_KEY: &str = "publication-adapter";
const MAX_PUBLICATION_RECORD_BYTES: usize = 16_384;

/// Capability-owned serialization and persistence for local publication effects.
/// Unknown persistence poisons this instance and latches separate quarantine evidence.
pub struct PublicationStore<'a> {
    root: &'a molten_local_materialization::local_store::DeliveryStoreRoot,
    _lease: std::fs::File,
    quarantine: transactional_reconciliation_core::QuarantineStatus,
}

#[derive(Debug, Clone)]
pub struct PublicationIntent {
    pub operation_ref: String,
    pub payload_ref: String,
    pub metadata: IoValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicationKey<'a> {
    pub operation_ref: &'a str,
    pub payload_ref: &'a str,
}

impl<'a> PublicationStore<'a> {
    pub fn open(root: &'a molten_local_materialization::local_store::DeliveryStoreRoot) -> Result<Self> {
        let lease = root
            .root()
            .open_database_file(&molten_local_materialization::local_store::Locator::parse("publication.lock")?)?;
        lease.lock().map_err(store_error)?;
        let db = open_publication_database(root)?;
        let quarantine = read_publication_health(&db)?;
        Ok(Self {
            root,
            _lease: lease,
            quarantine,
        })
    }

    pub fn quarantine_status(&self) -> transactional_reconciliation_core::QuarantineStatus {
        self.quarantine
    }

    pub fn require_healthy(&self) -> Result<()> {
        if self.quarantine == transactional_reconciliation_core::QuarantineStatus::Clear {
            Ok(())
        } else {
            Err(Failure::invalid_harness(
                "publication storage is quarantined; explicit storage reconciliation is required",
            ))
        }
    }

    // r[impl molten.audit_f03.recover_publication]
    pub fn reserve(&mut self, input: CheckRequest<'_>, metadata: &IoValue) -> Result<Decision> {
        self.require_healthy()?;
        let operation = validated_check_operation(input)?;
        let result = (|| {
            let db = open_publication_database(self.root)?;
            check_operation_in_store(&db, input, operation, Some(metadata))
        })();
        self.observe_persistence(result)
    }

    pub fn read(&mut self, key: PublicationKey<'_>) -> Result<Option<PublicationIntent>> {
        self.require_healthy()?;
        require_ref(key.operation_ref, molten_preserves_shell::FieldLabel("publication operation ref"))?;
        require_ref(key.payload_ref, molten_preserves_shell::FieldLabel("publication payload ref"))?;
        let result = (|| {
            let db = open_publication_database(self.root)?;
            let read = db.begin_read().map_err(store_error)?;
            let table = read.open_table(STORE_PUBLICATIONS).map_err(store_error)?;
            let encoded_key = publication_key(key);
            let Some(bytes) = table.get(encoded_key.as_str()).map_err(store_error)? else {
                return Ok(None);
            };
            let intent = decode_publication_intent(bytes.value())?;
            if intent.operation_ref != key.operation_ref || intent.payload_ref != key.payload_ref {
                return Err(Failure::invalid_harness("publication intent key conflicts with canonical identity"));
            }
            Ok(Some(intent))
        })();
        self.observe_persistence(result)
    }

    pub fn for_payload(&mut self, payload_ref: &str) -> Result<Vec<PublicationIntent>> {
        self.require_healthy()?;
        require_ref(payload_ref, molten_preserves_shell::FieldLabel("publication payload ref"))?;
        let result = (|| {
            let db = open_publication_database(self.root)?;
            read_publications_for_payload(&db, payload_ref)
        })();
        self.observe_persistence(result)
    }

    pub fn update(&mut self, intent: &PublicationIntent, metadata: &IoValue) -> Result<()> {
        self.require_healthy()?;
        let result = (|| {
            let db = open_publication_database(self.root)?;
            let write = db.begin_write().map_err(store_error)?;
            update_publication_intent(&write, intent, metadata)?;
            write.commit().map_err(store_error)
        })();
        self.observe_persistence(result)
    }

    // r[impl molten.audit_f03.uncertainty]
    pub fn quarantine(&mut self) -> Result<()> {
        self.quarantine = transactional_reconciliation_core::QuarantineStatus::Quarantined(
            transactional_reconciliation_core::QuarantineReason::CommitOutcomeUnknown,
        );
        let db = open_publication_database(self.root)?;
        let write = db.begin_write().map_err(store_error)?;
        {
            let mut table = write.open_table(STORE_PUBLICATION_HEALTH).map_err(store_error)?;
            table.insert(PUBLICATION_HEALTH_KEY, b"commit-outcome-unknown".as_slice()).map_err(store_error)?;
        }
        write.commit().map_err(store_error)
    }

    fn observe_persistence<T>(&mut self, result: Result<T>) -> Result<T> {
        match result {
            Ok(value) => Ok(value),
            Err(error) => match self.quarantine() {
                Ok(()) => Err(error),
                Err(quarantine_error) => Err(Failure::invalid_harness(format!(
                    "publication outcome unknown: {error}; quarantine persistence also failed: {quarantine_error}"
                ))),
            },
        }
    }
}

fn open_publication_database(
    root: &molten_local_materialization::local_store::DeliveryStoreRoot,
) -> Result<redb::Database> {
    let path = molten_local_materialization::local_store::Locator::parse(STORE_FILE)?;
    let is_existing = root.root().entry_kind_optional(&path)?.is_some();
    let file = if is_existing {
        root.root().open_database_file(&path)?
    } else {
        root.root().create_database_file(&path)?
    };
    if is_existing && file.metadata().map_err(Failure::from)?.len() == 0 {
        return Err(Failure::invalid_harness("existing publication database is empty; reconciliation is required"));
    }
    let mut builder = redb::Database::builder();
    // Redb also invokes repair callbacks while initializing a newly created empty file.
    // Only our no-replace acquisition authorizes that initialization; existing repair aborts.
    if is_existing {
        builder.set_repair_callback(|session| session.abort());
    }
    let db = builder.create_file(file).map_err(store_error)?;
    let write = db.begin_write().map_err(store_error)?;
    {
        write.open_table(STORE_WINDOWS).map_err(store_error)?;
        write.open_table(STORE_ENTRIES).map_err(store_error)?;
        write.open_table(STORE_RECEIPTS).map_err(store_error)?;
        write.open_table(STORE_PINS).map_err(store_error)?;
        write.open_table(STORE_PUBLICATIONS).map_err(store_error)?;
        write.open_table(STORE_PUBLICATION_HEALTH).map_err(store_error)?;
    }
    write.commit().map_err(store_error)?;
    Ok(db)
}

fn read_publication_health(db: &redb::Database) -> Result<transactional_reconciliation_core::QuarantineStatus> {
    let read = db.begin_read().map_err(store_error)?;
    let table = read.open_table(STORE_PUBLICATION_HEALTH).map_err(store_error)?;
    let Some(value) = table.get(PUBLICATION_HEALTH_KEY).map_err(store_error)? else {
        return Ok(transactional_reconciliation_core::QuarantineStatus::Clear);
    };
    let reason = if value.value() == b"commit-outcome-unknown" {
        transactional_reconciliation_core::QuarantineReason::CommitOutcomeUnknown
    } else {
        transactional_reconciliation_core::QuarantineReason::Corrupt
    };
    Ok(transactional_reconciliation_core::QuarantineStatus::Quarantined(reason))
}

fn publication_key(key: PublicationKey<'_>) -> String {
    format!("{}/{}", key.payload_ref, key.operation_ref)
}

fn publication_intent_bytes(key: PublicationKey<'_>, metadata: &IoValue) -> Result<Vec<u8>> {
    require_ref(key.operation_ref, molten_preserves_shell::FieldLabel("publication operation ref"))?;
    require_ref(key.payload_ref, molten_preserves_shell::FieldLabel("publication payload ref"))?;
    let value = record("delivery-publication-intent-v1", vec![
        string("molten.delivery.publication-intent.v1"),
        record("operation", vec![string(key.operation_ref)]),
        record("payload", vec![string(key.payload_ref)]),
        record("metadata", vec![metadata.clone()]),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    if bytes.len() > MAX_PUBLICATION_RECORD_BYTES {
        return Err(Failure::invalid_harness("publication intent exceeds bounded record size"));
    }
    Ok(bytes)
}

fn decode_publication_intent(bytes: &[u8]) -> Result<PublicationIntent> {
    if bytes.len() > MAX_PUBLICATION_RECORD_BYTES {
        return Err(Failure::invalid_harness("publication intent exceeds bounded record size"));
    }
    let value = molten_preserves_shell::parse_canonical_bytes(bytes)?;
    let fields = value
        .collect_simple_record("delivery-publication-intent-v1", Some(4))
        .ok_or_else(|| Failure::invalid_harness("expected delivery publication intent"))?;
    let schema_label = molten_preserves_shell::FieldLabel("delivery publication intent");
    require_schema(&fields[0], "molten.delivery.publication-intent.v1", schema_label)?;
    let metadata_value = molten_preserves_shell::value_to_iovalue(&fields[3]);
    let metadata_fields = metadata_value
        .collect_simple_record("metadata", Some(1))
        .ok_or_else(|| Failure::invalid_harness("expected publication metadata field"))?;
    let metadata = molten_preserves_shell::value_to_iovalue(&metadata_fields[0]);
    Ok(PublicationIntent {
        operation_ref: record_ref(&fields[1], "operation")?,
        payload_ref: record_ref(&fields[2], "payload")?,
        metadata,
    })
}

// r[impl molten.audit_f03.recover_publication]
pub(super) fn insert_publication_intent(
    write: &redb::WriteTransaction,
    entry: &DedupEntry,
    metadata: &IoValue,
) -> Result<()> {
    let pub_key = PublicationKey {
        operation_ref: &entry.operation_ref,
        payload_ref: &entry.payload_ref,
    };
    let (bytes, key) = (publication_intent_bytes(pub_key, metadata)?, publication_key(pub_key));
    let mut table = write.open_table(STORE_PUBLICATIONS).map_err(store_error)?;
    if table.get(key.as_str()).map_err(store_error)?.is_some() {
        return Err(Failure::invalid_harness("first dedup reservation conflicts with existing publication intent"));
    }
    table.insert(key.as_str(), bytes.as_slice()).map_err(store_error)?;
    Ok(())
}

// r[impl molten.audit_f03.preserve_state]
fn update_publication_intent(
    write: &redb::WriteTransaction,
    intent: &PublicationIntent,
    metadata: &IoValue,
) -> Result<()> {
    let pub_key = PublicationKey {
        operation_ref: &intent.operation_ref,
        payload_ref: &intent.payload_ref,
    };
    let key = publication_key(pub_key);
    let mut table = write.open_table(STORE_PUBLICATIONS).map_err(store_error)?;
    {
        let bytes = table
            .get(key.as_str())
            .map_err(store_error)?
            .ok_or_else(|| Failure::invalid_harness("publication intent disappeared before transition"))?;
        let prior = decode_publication_intent(bytes.value())?;
        if prior.operation_ref != intent.operation_ref
            || prior.payload_ref != intent.payload_ref
            || prior.metadata != intent.metadata
        {
            return Err(Failure::invalid_harness("publication intent changed before transition"));
        }
    }
    let bytes = publication_intent_bytes(pub_key, metadata)?;
    table.insert(key.as_str(), bytes.as_slice()).map_err(store_error)?;
    Ok(())
}

fn read_publications_for_payload(db: &redb::Database, payload_ref: &str) -> Result<Vec<PublicationIntent>> {
    let read = db.begin_read().map_err(store_error)?;
    let table = read.open_table(STORE_PUBLICATIONS).map_err(store_error)?;
    let (first, end) = (format!("{payload_ref}/"), format!("{payload_ref}0"));
    let mut intents = Vec::new();
    for item in table.range(first.as_str()..end.as_str()).map_err(store_error)? {
        let (key, bytes) = item.map_err(store_error)?;
        if intents.len() >= MAX_REFS {
            return Err(Failure::invalid_harness("too many publication intents for one control request"));
        }
        let intent = decode_publication_intent(bytes.value())?;
        let expected_key = publication_key(PublicationKey {
            operation_ref: &intent.operation_ref,
            payload_ref,
        });
        if intent.payload_ref != payload_ref || key.value() != expected_key {
            return Err(Failure::invalid_harness("publication index conflicts with canonical identity"));
        }
        intents.push(intent);
    }
    Ok(intents)
}
