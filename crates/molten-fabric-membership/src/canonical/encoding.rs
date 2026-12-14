use super::*;

pub(super) fn resource_value(resources: ResourceAmount) -> preserves::IOValue {
    molten_preserves_shell::record("fabric-resource-amount-v1", vec![
        field("cpu-millis", molten_preserves_shell::u64_value(resources.cpu_millis)),
        field("memory-bytes", molten_preserves_shell::u64_value(resources.memory_bytes)),
        field("storage-bytes", molten_preserves_shell::u64_value(resources.storage_bytes)),
    ])
}

pub(super) fn validate_evidence_ref(label: &str, value: &str) -> molten_node_host::error::Result<()> {
    const BLAKE3_PREFIX: &str = "blake3:";
    const BLAKE3_HEX_LENGTH: usize = 64;
    let is_valid = value.strip_prefix(BLAKE3_PREFIX).is_some_and(|hex| {
        hex.len() == BLAKE3_HEX_LENGTH && hex.chars().all(|character| matches!(character, '0'..='9' | 'a'..='f'))
    });
    if is_valid {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!("{label} ref is malformed")))
    }
}

pub(super) fn checked_increment(value: u64) -> molten_node_host::error::Result<u64> {
    value
        .checked_add(1)
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("membership readback count overflow"))
}

pub(super) fn validation_error<T: std::fmt::Debug>(label: &str, issues: &[T]) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label} validation failed: {issues:?}"))
}

pub(super) fn field(name: &str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record("field", vec![molten_preserves_shell::string(name), value])
}

pub(super) fn strings_value<'a>(values: impl IntoIterator<Item = &'a str>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values.into_iter().map(molten_preserves_shell::string).collect())
}

pub(super) fn optional_string(value: Option<&str>) -> preserves::IOValue {
    value.map_or_else(
        || molten_preserves_shell::sequence(Vec::new()),
        |value| molten_preserves_shell::sequence(vec![molten_preserves_shell::string(value)]),
    )
}

pub(super) fn sorted_strings_value<'a>(values: impl IntoIterator<Item = &'a str>) -> preserves::IOValue {
    let mut values = values.into_iter().collect::<Vec<_>>();
    values.sort_unstable();
    strings_value(values)
}

pub(super) fn checks(values: &[&str]) -> preserves::IOValue {
    strings_value(values.iter().copied())
}
