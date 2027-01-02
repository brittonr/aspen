use super::super::*;

pub(in super::super) fn parse_plan_value(value: &preserves::IOValue) -> molten_node_host::error::Result<Plan> {
    let record = value
        .collect_simple_record("filesystem-materialization-plan-v1", Some(MATERIALIZATION_PLAN_FIELD_COUNT))
        .ok_or_else(|| invalid("expected filesystem materialization plan"))?;
    let fields = record.fields_iter().cloned().collect::<Vec<_>>();
    let [
        schema_field,
        profile_field,
        replacement_field,
        members_field,
        summary_field,
        reserved_field,
        bounds_field,
    ] = fields.as_slice()
    else {
        return Err(invalid("materialization plan field count changed after parsing"));
    };
    let schema = required_preserves_string(schema_field, "materialization plan schema")?;
    if schema != MATERIALIZATION_PLAN_SCHEMA {
        return Err(invalid("unsupported materialization plan schema"));
    }
    let profile = required_named_string(profile_field, "profile")?;
    let replacement = parse_replacement_policy(&required_named_string(replacement_field, "replacement")?)?;
    let inputs = parse_plan_members(members_field)?;
    let summary = required_record_fields(summary_field, "summary", MATERIALIZATION_SUMMARY_FIELD_COUNT)?;
    let [summary_count_field, summary_bytes_field] = summary.as_slice() else {
        return Err(invalid("materialization plan summary field count changed after parsing"));
    };
    let summary_count = required_preserves_usize(summary_count_field, "materialization plan member count")?;
    let summary_bytes = required_preserves_u64(summary_bytes_field, "materialization plan total bytes")?;
    let reserved_top_level_names = parse_named_string_sequence(reserved_field, "reserved-top-level")?;
    let bounds = required_record_fields(bounds_field, "bounds", MATERIALIZATION_BOUNDS_FIELD_COUNT)?;
    let [
        max_members_field,
        max_member_bytes_field,
        max_total_bytes_field,
        max_path_bytes_field,
    ] = bounds.as_slice()
    else {
        return Err(invalid("materialization plan bounds field count changed after parsing"));
    };
    let policy = Policy {
        profile,
        replacement,
        max_members: required_preserves_usize(max_members_field, "materialization plan maximum members")?,
        max_member_bytes: required_preserves_u64(max_member_bytes_field, "materialization plan maximum member bytes")?,
        max_total_bytes: required_preserves_u64(max_total_bytes_field, "materialization plan maximum total bytes")?,
        max_path_bytes: required_preserves_usize(max_path_bytes_field, "materialization plan maximum path bytes")?,
        reserved_top_level_names,
    };
    let plan = plan(&policy, &inputs)?;
    if plan.members.len() != summary_count || plan.total_bytes != summary_bytes || plan.value != *value {
        return Err(invalid("materialization plan summary or canonical value is inconsistent"));
    }
    debug_assert_eq!(plan.members.len(), summary_count);
    debug_assert_eq!(plan.total_bytes, summary_bytes);
    Ok(plan)
}

fn parse_plan_members(
    members_field: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<Vec<MemberInput>> {
    let member_fields = required_record_fields(members_field, "members", 1)?;
    let member_values = member_fields[0]
        .collect_sequence()
        .ok_or_else(|| invalid("expected materialization plan member sequence"))?;
    if member_values.len() > HARD_MAX_MATERIALIZATION_MEMBERS {
        return Err(invalid("materialization plan member sequence exceeds item bound"));
    }
    let mut inputs = Vec::with_capacity(member_values.len());
    for member_value in member_values.iter() {
        let member_value = molten_preserves_shell::value_to_iovalue(member_value);
        let member = member_value
            .collect_simple_record("member", Some(MATERIALIZATION_PLAN_MEMBER_FIELD_COUNT))
            .ok_or_else(|| invalid("expected materialization plan member"))?;
        let member_fields = member.fields_iter().collect::<Vec<_>>();
        let [path_field, kind_field, content_ref_field, size_field] = member_fields.as_slice() else {
            return Err(invalid("materialization plan member field count changed after parsing"));
        };
        let kind = required_preserves_string(kind_field, "materialization plan member kind")?;
        if kind != MemberKind::RegularFile.as_str() {
            return Err(invalid(format!("unsupported materialization plan member kind {kind}")));
        }
        inputs.push(MemberInput {
            logical_path: required_preserves_string(path_field, "materialization plan member path")?,
            kind: MemberKind::RegularFile,
            expected_content_ref: required_preserves_string(
                content_ref_field,
                "materialization plan member content ref",
            )?,
            expected_bytes: required_preserves_u64(size_field, "materialization plan member size")?,
        });
    }
    debug_assert_eq!(inputs.len(), member_values.len());
    debug_assert!(inputs.len() <= HARD_MAX_MATERIALIZATION_MEMBERS);
    Ok(inputs)
}

pub(in super::super) fn required_record_fields(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    arity: usize,
) -> molten_node_host::error::Result<Vec<preserves::Value<preserves::IOValue>>> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(arity))
        .ok_or_else(|| invalid(format!("expected {label} record")))?;
    Ok(record.fields_iter().cloned().collect())
}

pub(in super::super) fn required_preserves_string(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| invalid(format!("expected string for {label}")))
}

pub(super) fn required_preserves_u64(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| invalid(format!("expected u64 for {label}")))?
        .map_err(|error| invalid(format!("u64 out of range for {label}: {error}")))
}

fn required_preserves_usize(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<usize> {
    let value = required_preserves_u64(value, label)?;
    usize::try_from(value).map_err(|_| invalid(format!("u64 does not fit usize for {label}")))
}

pub(super) fn required_named_string(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<String> {
    let fields = required_record_fields(value, label, 1)?;
    required_preserves_string(&fields[0], label)
}

pub(super) fn parse_named_string_sequence(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<Vec<String>> {
    let fields = required_record_fields(value, label, 1)?;
    let entries = fields[0]
        .collect_sequence()
        .ok_or_else(|| invalid(format!("expected string sequence for {label}")))?;
    if entries.len() > HARD_MAX_MATERIALIZATION_MEMBERS {
        return Err(invalid(format!("materialization receipt {label} exceeds item bound")));
    }
    entries.iter().map(|entry| required_preserves_string(entry, label)).collect()
}
