use super::*;

const INSTANCE_RECORD: &str = "native-instance-state-v3";
const LIFECYCLE_RECORD: &str = "native-instance-lifecycle-v3";
const USAGE_RECORD: &str = "native-instance-usage-v2";
pub(super) const OPERATION_RECORD: &str = "native-instance-operation-v2";
pub(super) const NONE_RECORD: &str = "none";
pub(super) const SOME_RECORD: &str = "some";
const INSTANCE_FIELD_COUNT: u64 = 19;
const LIFECYCLE_FIELD_COUNT: u64 = 6;
const USAGE_FIELD_COUNT: u64 = 6;
pub(super) const OPERATION_FIELD_COUNT: u64 = 8;
pub(super) const MAX_INSTANCE_COLLECTION_ITEMS: usize = 1_024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalInstanceRecord {
    pub record_ref: String,
    pub record: GuestInstanceRecord,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidRecord(String),
    Storage(String),
    Poisoned,
}

pub trait NativeHostJournal {
    fn save_instance(&mut self, record: &GuestInstanceRecord) -> Result<CanonicalInstanceRecord, Error>;

    fn latest_instance(&self, instance_id: &str) -> Result<Option<GuestInstanceRecord>, Error>;

    fn history(&self, instance_id: &str) -> Result<Vec<GuestInstanceRecord>, Error>;
}

#[derive(Debug, Clone)]
pub struct InMemory {
    records: Vec<CanonicalInstanceRecord>,
}

impl InMemory {
    /// A journal with no saved instance records.
    pub const fn empty() -> Self {
        Self { records: Vec::new() }
    }
}

impl Default for InMemory {
    fn default() -> Self {
        Self::empty()
    }
}

impl NativeHostJournal for InMemory {
    fn save_instance(&mut self, record: &GuestInstanceRecord) -> Result<CanonicalInstanceRecord, Error> {
        let canonical = canonical_instance_record(record).map_err(invalid)?;
        self.records.push(canonical.clone());
        Ok(canonical)
    }

    fn latest_instance(&self, instance_id: &str) -> Result<Option<GuestInstanceRecord>, Error> {
        Ok(self
            .records
            .iter()
            .rev()
            .find(|record| record.record.instance_id == instance_id)
            .map(|record| record.record.clone()))
    }

    fn history(&self, instance_id: &str) -> Result<Vec<GuestInstanceRecord>, Error> {
        Ok(self
            .records
            .iter()
            .filter(|record| record.record.instance_id == instance_id)
            .map(|record| record.record.clone())
            .collect())
    }
}

pub struct Durable {
    adapter: crate::fabric_durability::RedbDurableStateAdapter,
}

impl Durable {
    pub fn new(adapter: crate::fabric_durability::RedbDurableStateAdapter) -> Self {
        Self { adapter }
    }

    pub fn adapter(&self) -> &crate::fabric_durability::RedbDurableStateAdapter {
        &self.adapter
    }
}

// r[impl molten.system_extension.native_host.durability]
impl NativeHostJournal for Durable {
    fn save_instance(&mut self, record: &GuestInstanceRecord) -> Result<CanonicalInstanceRecord, Error> {
        let canonical = canonical_instance_record(record).map_err(invalid)?;
        let descriptor = &self.adapter.state().descriptor;
        let expected_sequence = self
            .adapter
            .state()
            .next_log_sequence()
            .map_err(|error| Error::Storage(format!("native journal sequence: {error:?}")))?;
        self.adapter
            .append(&crate::fabric_durability::AppendRequest {
                adapter_id: descriptor.adapter_id.clone(),
                namespace_id: descriptor.namespace_id.clone(),
                generation: descriptor.generation,
                expected_sequence,
                value: canonical.bytes.clone(),
                value_ref: canonical.record_ref.clone(),
                durability: crate::fabric_durability::DurabilityLevel::MachineLoss,
            })
            .map_err(|error| Error::Storage(error.to_string()))?;
        debug_assert!(!canonical.record_ref.is_empty());
        debug_assert!(!canonical.bytes.is_empty());
        Ok(canonical)
    }

    fn latest_instance(&self, instance_id: &str) -> Result<Option<GuestInstanceRecord>, Error> {
        for record in self.adapter.state().durable_log.iter().rev() {
            let decoded = decode_instance_record(&record.value).map_err(invalid)?;
            if decoded.instance_id == instance_id {
                return Ok(Some(decoded));
            }
        }
        Ok(None)
    }

    fn history(&self, instance_id: &str) -> Result<Vec<GuestInstanceRecord>, Error> {
        self.adapter
            .state()
            .durable_log
            .iter()
            .filter_map(|record| match decode_instance_record(&record.value) {
                Ok(decoded) if decoded.instance_id != instance_id => None,
                decoded => Some(decoded.map_err(invalid)),
            })
            .collect()
    }
}

// r[impl molten.system_extension.native_host.durability]
pub fn canonical_instance_record(
    record_input: &GuestInstanceRecord,
) -> crate::failures::Result<CanonicalInstanceRecord> {
    let value = instance_value(record_input);
    let record_ref = crate::codec::canonical_hash(&value)?;
    let bytes = crate::codec::canonical_bytes(&value)?;
    Ok(CanonicalInstanceRecord {
        record_ref,
        record: record_input.clone(),
        value,
        bytes,
    })
}

// r[impl molten.system_extension.native_host.durability]
pub fn decode_instance_record(bytes: &[u8]) -> crate::failures::Result<GuestInstanceRecord> {
    let decoded = crate::codec::strict_canonical_decode(bytes)?;
    let fields = crate::codec::simple_record_fields(&decoded.value, INSTANCE_RECORD, INSTANCE_FIELD_COUNT)?;
    let schema = crate::codec::required_string_field(&fields[0], "native instance schema")?;
    if schema != NATIVE_INSTANCE_STATE_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness("native instance schema mismatch"));
    }
    debug_assert_eq!(schema, NATIVE_INSTANCE_STATE_SCHEMA);
    debug_assert!(decoded.value.is_record());
    Ok(GuestInstanceRecord {
        schema,
        instance_id: crate::codec::required_string_field(&fields[1], "native instance id")?,
        extension_id: crate::codec::required_string_field(&fields[2], "native extension id")?,
        service_id: crate::codec::required_string_field(&fields[3], "native service id")?,
        manifest_ref: crate::codec::required_content_ref_string(&fields[4], "native manifest ref")?,
        executable_ref: crate::codec::required_content_ref_string(&fields[5], "native executable ref")?,
        profile_ref: crate::codec::required_content_ref_string(&fields[6], "native profile ref")?,
        state_schema_ref: crate::codec::required_content_ref_string(&fields[7], "native state schema ref")?,
        lifecycle: parse_lifecycle(&fields[8])?,
        usage: parse_usage(&fields[9])?,
        callback_sequence: required_u64(&fields[10], "native callback sequence")?,
        event_sequence: required_u64(&fields[11], "native event sequence")?,
        state_ref: parse_optional_ref(&fields[12], "native state ref")?,
        checkpoint_ref: parse_optional_ref(&fields[13], "native checkpoint ref")?,
        unresolved: parse_operations(&fields[14])?,
        completed_operations: parse_operations(&fields[15])?,
        completed_operation_refs: parse_refs(&fields[16], "completed operation refs")?,
        evidence_refs: parse_refs(&fields[17], "native evidence refs")?,
        is_accepting_ingress: required_bool(&fields[18], "native ingress state")?,
    })
}

fn instance_value(instance: &GuestInstanceRecord) -> preserves::IOValue {
    crate::codec::record(INSTANCE_RECORD, vec![
        crate::codec::string(&instance.schema),
        crate::codec::string(&instance.instance_id),
        crate::codec::string(&instance.extension_id),
        crate::codec::string(&instance.service_id),
        crate::codec::string(&instance.manifest_ref),
        crate::codec::string(&instance.executable_ref),
        crate::codec::string(&instance.profile_ref),
        crate::codec::string(&instance.state_schema_ref),
        lifecycle_value(&instance.lifecycle),
        usage_value(instance.usage),
        crate::codec::u64_value(instance.callback_sequence),
        crate::codec::u64_value(instance.event_sequence),
        optional_ref_value(instance.state_ref.as_deref()),
        optional_ref_value(instance.checkpoint_ref.as_deref()),
        crate::codec::sequence(instance.unresolved.iter().map(operation_value).collect()),
        crate::codec::sequence(instance.completed_operations.iter().map(operation_value).collect()),
        ref_sequence(&instance.completed_operation_refs),
        ref_sequence(&instance.evidence_refs),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(instance.is_accepting_ingress)),
    ])
}

fn lifecycle_value(state: &LifecycleState) -> preserves::IOValue {
    crate::codec::record(LIFECYCLE_RECORD, vec![
        crate::codec::u64_value(state.generation.get()),
        crate::codec::u64_value(state.incarnation.get()),
        crate::codec::string(state.phase.as_str()),
        crate::codec::u64_value(state.restart_attempts),
        crate::codec::string(state.health.as_str()),
        optional_ref_value(state.checkpoint_ref.as_deref()),
    ])
}

fn usage_value(usage: ResourceUsage) -> preserves::IOValue {
    crate::codec::record(USAGE_RECORD, vec![
        crate::codec::u64_value(usage.concurrent_callbacks),
        crate::codec::u64_value(usage.queued_events),
        crate::codec::u64_value(usage.inflight_bytes),
        crate::codec::u64_value(usage.open_streams),
        crate::codec::u64_value(usage.timers),
        crate::codec::u64_value(usage.effect_requests),
    ])
}

fn operation_value(operation: &GuestOperationRecord) -> preserves::IOValue {
    crate::codec::record(OPERATION_RECORD, vec![
        crate::codec::string(&operation.schema),
        crate::codec::string(&operation.operation_ref),
        crate::codec::string(&operation.parent_ref),
        crate::codec::string(operation.kind.as_str()),
        crate::codec::u64_value(operation.generation.get()),
        crate::codec::string(operation.state.as_str()),
        optional_ref_value(operation.terminal_ref.as_deref()),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(operation.is_retry_permitted)),
    ])
}

fn parse_lifecycle(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<LifecycleState> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = crate::codec::simple_record_fields(&value, LIFECYCLE_RECORD, LIFECYCLE_FIELD_COUNT)?;
    Ok(LifecycleState {
        generation: crate::system_extension::Generation::new(required_u64(&fields[0], "lifecycle generation")?),
        incarnation: crate::system_extension::Incarnation::new(required_u64(&fields[1], "lifecycle incarnation")?),
        phase: parse_phase(&crate::codec::required_string_field(&fields[2], "lifecycle phase")?)?,
        restart_attempts: required_u64(&fields[3], "lifecycle restart attempts")?,
        health: parse_health(&crate::codec::required_string_field(&fields[4], "lifecycle health")?)?,
        checkpoint_ref: parse_optional_ref(&fields[5], "lifecycle checkpoint ref")?,
    })
}

fn parse_usage(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<ResourceUsage> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = crate::codec::simple_record_fields(&value, USAGE_RECORD, USAGE_FIELD_COUNT)?;
    Ok(ResourceUsage {
        concurrent_callbacks: required_u64(&fields[0], "usage callbacks")?,
        queued_events: required_u64(&fields[1], "usage queue")?,
        inflight_bytes: required_u64(&fields[2], "usage bytes")?,
        open_streams: required_u64(&fields[3], "usage streams")?,
        timers: required_u64(&fields[4], "usage timers")?,
        effect_requests: required_u64(&fields[5], "usage effects")?,
    })
}

fn parse_operations(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<Vec<GuestOperationRecord>> {
    let values = crate::codec::required_sequence_field(value, "native operations")?;
    require_item_bound(values.len(), "native operations")?;
    values.iter().map(parse_operation).collect()
}
