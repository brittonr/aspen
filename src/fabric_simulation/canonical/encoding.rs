use super::*;

pub(super) fn fault_value(fault: &SimulationFaultAction) -> preserves::IOValue {
    crate::codec::record("fabric-simulation-fault-v1", vec![
        field("fault-id", crate::codec::string(&fault.fault_id)),
        field("kind", crate::codec::string(fault.kind.as_str())),
        field("target", crate::codec::string(&fault.target)),
        field("boundary", crate::codec::string(fault.boundary.as_str())),
        field("activate-at-choice", crate::codec::u64_value(fault.activate_at_choice)),
        field("duration-choices", optional_u64(fault.duration_choices)),
        field("resource-cost", crate::codec::u64_value(fault.resource_cost)),
        field("expected-observation", crate::codec::string(&fault.expected_observation)),
        field("direct-extension-state-mutation", crate::codec::bool_value(fault.direct_extension_state_mutation)),
    ])
}

pub(super) fn invariant_value(invariant: &SimulationInvariant) -> preserves::IOValue {
    match invariant {
        SimulationInvariant::Universal(kind) => {
            crate::codec::record("universal-invariant", vec![field("kind", crate::codec::string(kind.as_str()))])
        }
        SimulationInvariant::ExtensionSemantic { service, invariant_id } => {
            crate::codec::record("extension-invariant", vec![
                field("service", crate::codec::string(service.as_str())),
                field("invariant-id", crate::codec::string(invariant_id)),
            ])
        }
    }
}

pub(super) fn bounds_value(bounds: &SimulationBounds) -> preserves::IOValue {
    crate::codec::record("fabric-simulation-bounds-v1", vec![
        field("max-choices", crate::codec::u64_value(bounds.max_choices)),
        field("max-events", crate::codec::u64_value(bounds.max_events)),
        field("max-virtual-ticks", crate::codec::u64_value(bounds.max_virtual_ticks)),
        field("max-trace-bytes", crate::codec::u64_value(bounds.max_trace_bytes)),
        field("max-resource-units", crate::codec::u64_value(bounds.max_resource_units)),
        field("max-shrink-attempts", crate::codec::u64_value(bounds.max_shrink_attempts)),
    ])
}

pub(super) fn choice_record_value(record_value: &SchedulerChoiceRecord) -> crate::failures::Result<preserves::IOValue> {
    if record_value.semantic_output_ref.is_empty() || record_value.semantic_output_ref == PENDING_SEMANTIC_OUTPUT_REF {
        return Err(crate::failures::Failure::invalid_harness(
            "fabric simulation choice record lacks its executed semantic output ref",
        ));
    }
    Ok(crate::codec::record("fabric-simulation-choice-v1", vec![
        field("position", crate::codec::u64_value(record_value.position)),
        field("virtual-tick", crate::codec::u64_value(record_value.virtual_tick)),
        field(
            "eligible",
            crate::codec::sequence(record_value.eligible.iter().map(eligible_choice_value).collect()),
        ),
        field("selected", eligible_choice_value(&record_value.selected)),
        field("semantic-output-ref", crate::codec::string(&record_value.semantic_output_ref)),
    ]))
}

pub(super) fn eligible_choice_value(choice: &EligibleChoice) -> preserves::IOValue {
    crate::codec::record("eligible-choice-v1", vec![
        field("kind", crate::codec::string(choice.kind.as_str())),
        field("choice-id", crate::codec::string(&choice.choice_id)),
        field("node-id", crate::codec::string(&choice.node_id)),
        field("generation", crate::codec::u64_value(choice.generation)),
        field("ready-at-tick", crate::codec::u64_value(choice.ready_at_tick)),
    ])
}

pub(super) fn invariant_result_value(result: &InvariantResult) -> preserves::IOValue {
    crate::codec::record("fabric-simulation-invariant-result-v1", vec![
        field("invariant", invariant_value(&result.invariant)),
        field("passed", crate::codec::bool_value(result.passed)),
        field("first-failure-sequence", optional_u64(result.first_failure_sequence)),
    ])
}

pub(super) fn optional_divergence_value(divergence: Option<&ReplayDivergence>) -> preserves::IOValue {
    match divergence {
        None => crate::codec::record("none", Vec::new()),
        Some(divergence) => {
            crate::codec::record("some", vec![crate::codec::record("fabric-simulation-divergence-v1", vec![
                field("position", crate::codec::u64_value(divergence.position)),
                field("expected-choice-id", crate::codec::string(&divergence.expected_choice_id)),
                field("eligible-choice-ids", strings_value(divergence.eligible_choice_ids.iter().map(String::as_str))),
                field("diagnostic", crate::codec::string(&divergence.diagnostic)),
            ])])
        }
    }
}

pub(super) fn record_optional_divergence(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<Option<String>> {
    let field_value = named_field_value(value, "first-divergence")?;
    if field_value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let some = field_value
        .collect_simple_record("some", Some(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected optional simulation divergence"))?;
    Ok(Some(crate::codec::canonical_hash((&some[0]).into())?))
}

pub(super) fn validate_count(label: &str, actual: usize) -> crate::failures::Result<()> {
    if actual > MAX_CANONICAL_SIMULATION_ITEMS {
        Err(crate::failures::Failure::invalid_harness(format!(
            "fabric simulation {label} count {actual} exceeds {MAX_CANONICAL_SIMULATION_ITEMS}"
        )))
    } else {
        Ok(())
    }
}

pub(super) fn validate_refs(label: &str, refs: &[String]) -> crate::failures::Result<()> {
    validate_count(label, refs.len())?;
    for reference in refs {
        crate::codec::validate_content_ref(reference)?;
    }
    Ok(())
}

pub(super) fn u64_len(value: usize) -> crate::failures::Result<preserves::IOValue> {
    let converted = u64::try_from(value)
        .map_err(|_| crate::failures::Failure::invalid_harness("fabric simulation collection length overflow"))?;
    Ok(crate::codec::u64_value(converted))
}

pub(super) fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    crate::codec::record(label, vec![value])
}

pub(super) fn checks(values: &[&str]) -> preserves::IOValue {
    field("checks", strings_value(values.iter().copied()))
}

pub(super) fn strings_value<'a>(values: impl IntoIterator<Item = &'a str>) -> preserves::IOValue {
    crate::codec::sequence(values.into_iter().map(crate::codec::string).collect())
}

pub(super) fn optional_string(value: Option<&str>) -> preserves::IOValue {
    match value {
        Some(value) => crate::codec::record("some", vec![crate::codec::string(value)]),
        None => crate::codec::record("none", Vec::new()),
    }
}

pub(super) fn optional_u64(value: Option<u64>) -> preserves::IOValue {
    match value {
        Some(value) => crate::codec::record("some", vec![crate::codec::u64_value(value)]),
        None => crate::codec::record("none", Vec::new()),
    }
}

pub(super) fn record_string_field(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<String> {
    required_string(&named_field_value(value, label)?, label)
}

pub(super) fn record_u64_field(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<u64> {
    named_field_value(value, label)?
        .as_u64()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected u64 for {label}")))?
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("u64 out of range for {label}: {error}")))
}

pub(super) fn record_string_sequence_field(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<Vec<String>> {
    let field_value = named_field_value(value, label)?;
    let sequence = field_value
        .as_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected sequence for {label}")))?;
    sequence.map(|item| required_string(&item, label)).collect()
}

pub(super) fn named_field_value(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<preserves::Value<preserves::IOValue>> {
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected named field {label}")))?;
    Ok(fields[0].clone())
}

pub(super) fn required_string(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected string for {label}")))
}
