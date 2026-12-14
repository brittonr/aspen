pub(super) fn record_bool_field(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<bool> {
    named_field_value(value, label)?
        .as_boolean()
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected bool for {label}")))
}

pub(super) fn named_field_value(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<preserves::Value<preserves::IOValue>> {
    const NAMED_FIELD_ARITY: usize = 2;
    let fields = value
        .collect_simple_record("field", Some(NAMED_FIELD_ARITY))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected named field {label}")))?;
    let actual = required_string(&fields[0], "field-name")?;
    if actual != label {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "expected field {label}, found {actual}"
        )));
    }
    Ok(fields[1].clone())
}

pub(super) fn required_string(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<String> {
    molten_preserves_shell::required_string_field(value, label)
}

pub(super) fn validation_error<T: std::fmt::Debug>(label: &str, issues: &[T]) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label} validation failed: {issues:?}"))
}
