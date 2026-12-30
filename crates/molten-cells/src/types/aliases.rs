pub(crate) use redb::ReadableDatabase;
pub(crate) use redb::ReadableTable;

pub(crate) type Database = redb::Database;
pub(crate) type IoValue = preserves::IOValue;
pub(crate) type MoltenError = molten_node_host::error::Failure;
pub(crate) type Path = std::path::Path;
pub(crate) type Result<T> = molten_node_host::error::Result<T>;
pub(crate) type Value<T> = preserves::Value<T>;

pub(crate) const ADAPTER_KIND_STORAGE: &str = molten_actions::ADAPTER_KIND_STORAGE;
pub(crate) type EffectScope = molten_actions::EffectScope;

pub(crate) fn effect_handle_value(input: &molten_actions::EffectHandleInput) -> Result<IoValue> {
    molten_actions::effect_handle_value(input)
}

pub(crate) fn handler_binding_value(input: &molten_actions::HandlerBindingInput) -> Result<IoValue> {
    molten_actions::handler_binding_value(input)
}

pub(crate) fn validate_handle_for_request(
    handler_value: &IoValue,
    handle_value: &IoValue,
    request: &molten_actions::EffectHandleRequest<'_>,
) -> Result<molten_actions::EffectHandleValidation> {
    molten_actions::validate_handle_for_request(handler_value, handle_value, request)
}

pub(crate) fn canonical_bytes(value: &IoValue) -> Result<Vec<u8>> {
    molten_preserves_shell::canonical_bytes(value)
}

pub(crate) fn canonical_hash(value: &IoValue) -> Result<String> {
    molten_preserves_shell::canonical_hash(value)
}

pub(crate) fn parse_canonical_bytes(bytes: &[u8]) -> Result<IoValue> {
    molten_preserves_shell::parse_canonical_bytes(bytes)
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

pub(crate) fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    molten_preserves_shell::value_to_iovalue(value)
}
