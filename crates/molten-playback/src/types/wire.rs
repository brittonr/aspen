pub(crate) type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
pub(crate) type OrderedSet<T> = std::collections::BTreeSet<T>;
pub(crate) type IoValue = preserves::IOValue;
pub(crate) type Path = std::path::Path;
pub(crate) type PreservesValue<T> = preserves::Value<T>;
pub(crate) type Result<T> = molten_node_host::error::Result<T>;

pub const DEFAULT_FIXED_V1_CHUNK_SIZE: u64 = 64 * 1024;
pub(crate) const DETERMINISTIC_CHAOS_SCHEDULE_SCHEMA: &str =
    molten_preserves_shell::DETERMINISTIC_CHAOS_SCHEDULE_SCHEMA;
pub(crate) const DETERMINISTIC_EFFECT_LOG_SCHEMA: &str = molten_preserves_shell::DETERMINISTIC_EFFECT_LOG_SCHEMA;
pub(crate) const DETERMINISTIC_FIRST_DIVERGENCE_SCHEMA: &str =
    molten_preserves_shell::DETERMINISTIC_FIRST_DIVERGENCE_SCHEMA;
pub(crate) const DETERMINISTIC_FIXTURE_RECORD_SCHEMA: &str =
    molten_preserves_shell::DETERMINISTIC_FIXTURE_RECORD_SCHEMA;
pub(crate) const DETERMINISTIC_INTEGRATION_GATE_SCHEMA: &str =
    molten_preserves_shell::DETERMINISTIC_INTEGRATION_GATE_SCHEMA;
pub(crate) const DETERMINISTIC_REPLAY_INDEX_SCHEMA: &str = molten_preserves_shell::DETERMINISTIC_REPLAY_INDEX_SCHEMA;
pub(crate) const DETERMINISTIC_REPLAY_ROLLUP_SCHEMA: &str = molten_preserves_shell::DETERMINISTIC_REPLAY_ROLLUP_SCHEMA;
pub(crate) const DETERMINISTIC_REPLAY_VERIFY_SCHEMA: &str = molten_preserves_shell::DETERMINISTIC_REPLAY_VERIFY_SCHEMA;
pub(crate) const DETERMINISTIC_RUN_IDENTITY_SCHEMA: &str = molten_preserves_shell::DETERMINISTIC_RUN_IDENTITY_SCHEMA;
pub(crate) const DETERMINISTIC_TRACE_PRIVACY_SCHEMA: &str = molten_preserves_shell::DETERMINISTIC_TRACE_PRIVACY_SCHEMA;
pub(crate) const DETERMINISTIC_TURN_JOURNAL_SCHEMA: &str = molten_preserves_shell::DETERMINISTIC_TURN_JOURNAL_SCHEMA;

pub(crate) const DEFAULT_ARTIFACT_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
pub(crate) const DEFAULT_CLOSURE_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
pub(crate) const DEFAULT_INITIAL_STATE_REF: &str =
    "blake3:3333333333333333333333333333333333333333333333333333333333333333";
pub(crate) const DEFAULT_SCHEMA_REF: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
pub(crate) const DEFAULT_POLICY_REF: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
pub(crate) const DEFAULT_CAPABILITY_REF: &str =
    "blake3:6666666666666666666666666666666666666666666666666666666666666666";
pub(crate) const DEFAULT_REVOCATION_REF: &str =
    "blake3:7777777777777777777777777777777777777777777777777777777777777777";
pub(crate) const DEFAULT_HANDLER_PROFILE_REF: &str =
    "blake3:8888888888888888888888888888888888888888888888888888888888888888";
pub(crate) const DEFAULT_SEED_REF: &str = "blake3:9999999999999999999999999999999999999999999999999999999999999999";
pub(crate) const DEFAULT_RUNTIME_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(crate) const DEFAULT_TOOL_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub(crate) const MAX_REPLAY_ROLLUP_INPUTS: usize = 1024;
pub(crate) const MAX_REPLAY_INDEX_INPUTS: usize = 4096;
pub(crate) const FIXTURE_RECORD_FIELD_COUNT: usize = 9;
pub(crate) const FIXTURE_SCHEMA_INDEX: usize = 0;
pub(crate) const FIXTURE_IDENTITY_REF_INDEX: usize = 1;
pub(crate) const FIXTURE_IDENTITY_VALUE_INDEX: usize = 2;
pub(crate) const FIXTURE_EFFECT_LOG_REF_INDEX: usize = 3;
pub(crate) const FIXTURE_EFFECT_LOG_VALUE_INDEX: usize = 4;
pub(crate) const FIXTURE_TURN_JOURNALS_INDEX: usize = 5;
pub(crate) const FIXTURE_OUTPUT_REF_INDEX: usize = 6;
pub(crate) const FIXTURE_FINAL_STATE_REF_INDEX: usize = 7;
pub(crate) const TURN_JOURNAL_FIELD_COUNT: usize = 13;
pub(crate) const TURN_JOURNAL_SCHEMA_INDEX: usize = 0;
pub(crate) const TURN_JOURNAL_SCHEDULER_REF_INDEX: usize = 3;
pub(crate) const TURN_JOURNAL_INPUT_REF_INDEX: usize = 4;
pub(crate) const TURN_JOURNAL_EFFECT_REQUEST_REF_INDEX: usize = 6;
pub(crate) const TURN_JOURNAL_EFFECT_RESPONSE_REF_INDEX: usize = 7;
pub(crate) const TURN_JOURNAL_POLICY_DECISION_REF_INDEX: usize = 8;
pub(crate) const TURN_JOURNAL_ACTION_REF_INDEX: usize = 9;
pub(crate) const TURN_JOURNAL_RECEIPT_REF_INDEX: usize = 10;
pub(crate) const TURN_JOURNAL_OUTPUT_REF_INDEX: usize = 11;
pub(crate) const TURN_JOURNAL_AFTER_STATE_REF_INDEX: usize = 12;

pub(crate) fn canonical_bytes(value: &IoValue) -> Result<Vec<u8>> {
    molten_preserves_shell::canonical_bytes(value)
}

pub(crate) fn canonical_hash(value: &IoValue) -> Result<String> {
    molten_preserves_shell::canonical_hash(value)
}

pub(crate) fn content_ref_hex(value: &str) -> Result<&str> {
    molten_preserves_shell::content_ref_hex(value)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlaybackChunkPut {
    pub manifest_ref: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlaybackChunkRangeRead {
    pub bytes: Vec<u8>,
    pub receipt_value: IoValue,
}

/// Narrow chunk-storage port for manifest-backed deterministic replay bundles.
pub trait PlaybackChunkStore {
    fn put_bytes(
        &self,
        chunk_root: &Path,
        object_kind: &str,
        bytes: &[u8],
        chunk_size: u64,
    ) -> Result<PlaybackChunkPut>;

    fn range_read(
        &self,
        chunk_root: &Path,
        manifest_ref: &str,
        offset: u64,
        length: u64,
    ) -> Result<PlaybackChunkRangeRead>;
}

pub(crate) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

pub(crate) fn sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

pub(crate) fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}

pub(crate) fn u64_value(value: u64) -> IoValue {
    molten_preserves_shell::u64_value(value)
}

pub(crate) fn validate_content_ref(value: &str) -> Result<()> {
    molten_preserves_shell::validate_content_ref(value)
}

pub(crate) fn value_to_iovalue(value: &PreservesValue<IoValue>) -> IoValue {
    molten_preserves_shell::value_to_iovalue(value)
}

#[cfg(test)]
pub(crate) fn parse_canonical_bytes(bytes: &[u8]) -> Result<IoValue> {
    molten_preserves_shell::parse_canonical_bytes(bytes)
}

#[cfg(test)]
pub(crate) fn to_text(value: &IoValue) -> Result<String> {
    molten_preserves_shell::to_text(value)
}
