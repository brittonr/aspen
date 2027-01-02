use super::*;

pub(super) fn resource_value(resources: ResourceAmount) -> preserves::IOValue {
    molten_preserves_shell::record("fabric-resource-amount-v1", vec![
        field("cpu-millis", molten_preserves_shell::u64_value(resources.cpu_millis)),
        field("memory-bytes", molten_preserves_shell::u64_value(resources.memory_bytes)),
        field("storage-bytes", molten_preserves_shell::u64_value(resources.storage_bytes)),
    ])
}

pub(super) fn validate_evidence_ref(
    label: molten_preserves_shell::FieldLabel<'_>,
    value: &str,
) -> molten_node_host::error::Result<()> {
    const BLAKE3_PREFIX: &str = "blake3:";
    const BLAKE3_HEX_LENGTH: usize = 64;
    let is_valid = value.strip_prefix(BLAKE3_PREFIX).is_some_and(|hex| {
        hex.len() == BLAKE3_HEX_LENGTH && hex.chars().all(|character| matches!(character, '0'..='9' | 'a'..='f'))
    });
    if is_valid {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!("{} ref is malformed", label.0)))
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

pub(super) fn role_requirements_value(requirements: &RoleRequirements) -> preserves::IOValue {
    let required_labels: Vec<_> = requirements
        .required_labels
        .iter()
        .map(|constraint| {
            molten_preserves_shell::record("fabric-required-label-v1", vec![
                molten_preserves_shell::string(&constraint.key),
                optional_string(constraint.value.as_deref()),
                molten_preserves_shell::string(constraint.minimum_authority.as_str()),
            ])
        })
        .collect();
    let preferred_labels: Vec<_> = requirements
        .preferred_labels
        .iter()
        .map(|preference| {
            molten_preserves_shell::record("fabric-preferred-label-v1", vec![
                molten_preserves_shell::string(&preference.key),
                molten_preserves_shell::string(&preference.value),
                molten_preserves_shell::string(preference.minimum_authority.as_str()),
                molten_preserves_shell::u64_value(u64::from(preference.weight)),
            ])
        })
        .collect();
    debug_assert_eq!(required_labels.len(), requirements.required_labels.len());
    debug_assert_eq!(preferred_labels.len(), requirements.preferred_labels.len());
    molten_preserves_shell::record("fabric-role-requirements-v1", vec![
        field("extension-id", molten_preserves_shell::string(&requirements.extension_id)),
        field("service-id", molten_preserves_shell::string(&requirements.service_id)),
        field("role-kind", molten_preserves_shell::string(&requirements.role_kind)),
        field("replica-count", molten_preserves_shell::u64_value(u64::from(requirements.replica_count))),
        field("per-replica", resource_value(requirements.per_replica)),
        field("required-features", strings_value(requirements.required_features.iter().map(String::as_str))),
        field("required-labels", molten_preserves_shell::sequence(required_labels)),
        field("preferred-labels", molten_preserves_shell::sequence(preferred_labels)),
        field(
            "anti-affinity-label-keys",
            strings_value(requirements.anti_affinity_label_keys.iter().map(String::as_str)),
        ),
        field("distinct-nodes", bool_atom(requirements.distinct_nodes)),
        field("avoid-suspected", bool_atom(requirements.avoid_suspected)),
        field("allow-degraded", bool_atom(requirements.allow_degraded)),
    ])
}

fn bool_atom(value: bool) -> preserves::IOValue {
    molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(value))
}
