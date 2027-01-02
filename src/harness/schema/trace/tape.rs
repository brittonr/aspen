use preserves::ValueImpl;

const MAX_HARNESS_EFFECT_LOG_ENTRIES: usize = 100_000;

const _: () = assert!(MAX_HARNESS_EFFECT_LOG_ENTRIES <= 1_000_000);

pub fn effect_log_value(entries: &[super::super::model::observed::EffectLogEntry]) -> preserves::IOValue {
    crate::codec::record("effect-log-v1", vec![
        crate::codec::string(crate::codec::HARNESS_EFFECT_LOG_SCHEMA),
        crate::codec::sequence(
            entries
                .iter()
                .map(|entry| {
                    crate::codec::record("effect-entry", vec![
                        crate::codec::u64_value(entry.sequence),
                        entry.request.clone(),
                        entry.response.clone(),
                    ])
                })
                .collect(),
        ),
    ])
}

pub(in super::super) fn parse_effect_log(
    value: &preserves::IOValue,
) -> crate::failures::Result<Vec<super::super::model::observed::EffectLogEntry>> {
    let effect_log = super::super::model::fields::simple_record(value, "effect-log-v1", 2)?;
    let schema = super::super::model::fields::required_string(&effect_log[0], "effect log schema")?;
    if schema != crate::codec::HARNESS_EFFECT_LOG_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported effect log schema {schema}; expected {}",
            crate::codec::HARNESS_EFFECT_LOG_SCHEMA
        )));
    }
    let entry_values = super::super::model::fields::required_sequence(&effect_log[1], "effect log entries")?;
    let mut entries = Vec::with_capacity(entry_values.len());
    for (position, entry) in entry_values.iter().enumerate() {
        let entry_value = crate::codec::value_to_iovalue(entry);
        let entry_record = super::super::model::fields::simple_record(&entry_value, "effect-entry", 3)?;
        let sequence = super::super::model::fields::required_u64(&entry_record[0], "effect entry sequence")?;
        if sequence != position as u64 {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "effect log sequence mismatch at position {position}: got {sequence}"
            )));
        }
        let request = crate::codec::value_to_iovalue(&entry_record[1]);
        let response = crate::codec::value_to_iovalue(&entry_record[2]);
        let request_sequence = effect_request_sequence(&request)?;
        let response_sequence = effect_response_sequence_and_value(&response)?.0;
        if sequence != request_sequence || sequence != response_sequence {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "effect entry {sequence} request/response sequence mismatch"
            )));
        }
        entries.push(super::super::model::observed::EffectLogEntry {
            sequence,
            request,
            response,
        });
    }
    debug_assert_eq!(schema, crate::codec::HARNESS_EFFECT_LOG_SCHEMA);
    debug_assert_eq!(entries.len(), entry_values.len());
    Ok(entries)
}

pub fn effect_log_from_observations(
    observations: &[super::super::model::observed::Observation],
) -> crate::failures::Result<Vec<super::super::model::observed::EffectLogEntry>> {
    let mut entries = Vec::new();
    let mut pending_request: Option<(u64, preserves::IOValue)> = None;
    for observation in observations {
        for event in &observation.events {
            match event_boundary(event) {
                super::super::model::observed::EventBoundary::EffectRequest => {
                    let sequence = effect_request_sequence(event)?;
                    if pending_request.is_some() {
                        return Err(crate::failures::Failure::invalid_harness(
                            "nested effect request without response",
                        ));
                    }
                    pending_request = Some((sequence, event.clone()));
                }
                super::super::model::observed::EventBoundary::EffectResponse => {
                    let (sequence, _value) = effect_response_sequence_and_value(event)?;
                    let Some((request_sequence, request)) = pending_request.take() else {
                        return Err(crate::failures::Failure::invalid_harness("effect response without request"));
                    };
                    if sequence != request_sequence {
                        return Err(crate::failures::Failure::invalid_harness(format!(
                            "effect response sequence {sequence} does not match request sequence {request_sequence}"
                        )));
                    }
                    push_bounded(
                        &mut entries,
                        super::super::model::observed::EffectLogEntry {
                            sequence,
                            request,
                            response: event.clone(),
                        },
                        MAX_HARNESS_EFFECT_LOG_ENTRIES,
                        "harness effect log entries",
                    )?;
                }
                super::super::model::observed::EventBoundary::PolicyDecision
                | super::super::model::observed::EventBoundary::ActorInput
                | super::super::model::observed::EventBoundary::HostcallRequest
                | super::super::model::observed::EventBoundary::HostcallDecision
                | super::super::model::observed::EventBoundary::ActorOutput
                | super::super::model::observed::EventBoundary::SteelExecution
                | super::super::model::observed::EventBoundary::WasmExecution
                | super::super::model::observed::EventBoundary::RuntimePredicate
                | super::super::model::observed::EventBoundary::Trace => {}
            }
        }
    }
    if pending_request.is_some() {
        return Err(crate::failures::Failure::invalid_harness("effect request without response"));
    }
    debug_assert!(pending_request.is_none());
    debug_assert!(entries.len() <= MAX_HARNESS_EFFECT_LOG_ENTRIES);
    Ok(entries)
}

pub fn append_effect_entries_from_events(
    events: &[preserves::IOValue],
    entries: &mut impl crate::bounded::VecSink<super::super::model::observed::EffectLogEntry>,
) -> crate::failures::Result<()> {
    let mut pending_request: Option<(u64, preserves::IOValue)> = None;
    for event in events {
        match event_boundary(event) {
            super::super::model::observed::EventBoundary::EffectRequest => {
                let sequence = effect_request_sequence(event)?;
                if pending_request.is_some() {
                    return Err(crate::failures::Failure::invalid_harness("nested effect request without response"));
                }
                pending_request = Some((sequence, event.clone()));
            }
            super::super::model::observed::EventBoundary::EffectResponse => {
                let (sequence, _value) = effect_response_sequence_and_value(event)?;
                let Some((request_sequence, request)) = pending_request.take() else {
                    return Err(crate::failures::Failure::invalid_harness("effect response without request"));
                };
                if sequence != request_sequence {
                    return Err(crate::failures::Failure::invalid_harness(format!(
                        "effect response sequence {sequence} does not match request sequence {request_sequence}"
                    )));
                }
                push_bounded(
                    &mut *entries,
                    super::super::model::observed::EffectLogEntry {
                        sequence,
                        request,
                        response: event.clone(),
                    },
                    MAX_HARNESS_EFFECT_LOG_ENTRIES,
                    "harness effect log entries",
                )?;
            }
            super::super::model::observed::EventBoundary::PolicyDecision
            | super::super::model::observed::EventBoundary::ActorInput
            | super::super::model::observed::EventBoundary::HostcallRequest
            | super::super::model::observed::EventBoundary::HostcallDecision
            | super::super::model::observed::EventBoundary::ActorOutput
            | super::super::model::observed::EventBoundary::SteelExecution
            | super::super::model::observed::EventBoundary::WasmExecution
            | super::super::model::observed::EventBoundary::RuntimePredicate
            | super::super::model::observed::EventBoundary::Trace => {}
        }
    }
    if pending_request.is_some() {
        return Err(crate::failures::Failure::invalid_harness("effect request without response"));
    }
    debug_assert!(pending_request.is_none());
    debug_assert!(entries.item_count() <= MAX_HARNESS_EFFECT_LOG_ENTRIES);
    Ok(())
}

pub(in super::super) fn push_bounded<T>(
    values: &mut impl crate::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    label: &str,
) -> crate::failures::Result<()> {
    let count = values
        .item_count()
        .checked_add(1)
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("{label} count overflow")))?;
    if count > maximum {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{label} count {count} exceeds maximum {maximum}"
        )));
    }
    values.push_item(value);
    Ok(())
}

pub fn effect_response_sequence_and_value(value: &preserves::IOValue) -> crate::failures::Result<(u64, u64)> {
    let response = value
        .collect_simple_record("effect-response", None)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected effect-response record"))?;
    let arity = response.fields_iter().count();
    if arity != 4 && arity != 5 {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "effect-response arity must be 4 or 5, got {arity}"
        )));
    }
    let sequence = super::super::model::fields::required_u64(&response[2], "effect response sequence")?;
    let value_index = arity.saturating_sub(1);
    let value = super::super::model::fields::required_u64(&response[value_index], "effect response value")?;
    Ok((sequence, value))
}

pub fn effect_request_sequence(value: &preserves::IOValue) -> crate::failures::Result<u64> {
    let request = value
        .collect_simple_record("effect-request", None)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected effect-request record"))?;
    let arity = request.fields_iter().count();
    if arity != 3 && arity != 4 {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "effect-request arity must be 3 or 4, got {arity}"
        )));
    }
    super::super::model::fields::required_u64(&request[2], "effect request sequence")
}

pub fn event_boundary(value: &preserves::IOValue) -> super::super::model::observed::EventBoundary {
    if value.collect_simple_record("effect-request", None).is_some() {
        return super::super::model::observed::EventBoundary::EffectRequest;
    }
    if value.collect_simple_record("effect-response", None).is_some() {
        return super::super::model::observed::EventBoundary::EffectResponse;
    }
    if value.collect_simple_record("admission-decision-v1", None).is_some() {
        return super::super::model::observed::EventBoundary::PolicyDecision;
    }
    if value.collect_simple_record("actor-input-v1", None).is_some() {
        return super::super::model::observed::EventBoundary::ActorInput;
    }
    if value.collect_simple_record("hostcall-request-v1", None).is_some() {
        return super::super::model::observed::EventBoundary::HostcallRequest;
    }
    if value.collect_simple_record("hostcall-decision-v1", None).is_some() {
        return super::super::model::observed::EventBoundary::HostcallDecision;
    }
    if value.collect_simple_record("actor-output-v1", None).is_some() {
        return super::super::model::observed::EventBoundary::ActorOutput;
    }
    if value.collect_simple_record("steel-execution-receipt-v1", None).is_some() {
        return super::super::model::observed::EventBoundary::SteelExecution;
    }
    if value.collect_simple_record("wasm-execution-receipt-v1", None).is_some() {
        return super::super::model::observed::EventBoundary::WasmExecution;
    }
    if value.collect_simple_record("runtime-predicate-receipt-v1", None).is_some() {
        return super::super::model::observed::EventBoundary::RuntimePredicate;
    }
    debug_assert!(value.collect_simple_record("effect-request", None).is_none());
    debug_assert!(value.collect_simple_record("admission-decision-v1", None).is_none());
    super::super::model::observed::EventBoundary::Trace
}
