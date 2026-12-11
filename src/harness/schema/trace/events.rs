type Result<T> = crate::failures::Result<T>;

/// The `IOValue` a harness trace embeds for a runtime value.
fn embedded(value: &crate::testbed::nucleus::RuntimeValue) -> Result<preserves::IOValue> {
    crate::engine::runtime_value_iovalue(value)
}

pub fn step_value(step: &crate::testbed::nucleus::CoreStep) -> Result<preserves::IOValue> {
    Ok(match step {
        crate::testbed::nucleus::CoreStep::Send { from, to, body } => {
            crate::codec::record("send", vec![crate::codec::string(from), crate::codec::string(to), embedded(body)?])
        }
        crate::testbed::nucleus::CoreStep::Observe { actor, pattern } => {
            crate::codec::record("observe", vec![crate::codec::string(actor), embedded(pattern)?])
        }
        crate::testbed::nucleus::CoreStep::Assert { actor, value } => {
            crate::codec::record("assert", vec![crate::codec::string(actor), embedded(value)?])
        }
        crate::testbed::nucleus::CoreStep::Retract { actor, value } => {
            crate::codec::record("retract", vec![crate::codec::string(actor), embedded(value)?])
        }
        crate::testbed::nucleus::CoreStep::Clock { actor } => {
            crate::codec::record("clock", vec![crate::codec::string(actor)])
        }
        crate::testbed::nucleus::CoreStep::Random { actor, upper } => {
            crate::codec::record("random", vec![crate::codec::string(actor), crate::codec::u64_value(*upper)])
        }
    })
}

pub fn event_value(event: &crate::testbed::nucleus::CoreEvent) -> Result<preserves::IOValue> {
    Ok(match event {
        crate::testbed::nucleus::CoreEvent::MessageDelivered { from, to, body } => {
            texts_record("message-delivered", &[from, to], Some(embedded(body)?))
        }
        crate::testbed::nucleus::CoreEvent::ObserveRegistered { actor, pattern } => {
            texts_record("observe-registered", &[actor], Some(embedded(pattern)?))
        }
        crate::testbed::nucleus::CoreEvent::AssertionObserved { observer, owner, value } => {
            texts_record("assertion-observed", &[observer, owner], Some(embedded(value)?))
        }
        crate::testbed::nucleus::CoreEvent::AssertionCommitted { actor, value } => {
            texts_record("assertion-committed", &[actor], Some(embedded(value)?))
        }
        crate::testbed::nucleus::CoreEvent::AssertionRetracted { actor, value } => {
            texts_record("assertion-retracted", &[actor], Some(embedded(value)?))
        }
        crate::testbed::nucleus::CoreEvent::AssertionRetractionObserved { observer, owner, value } => {
            texts_record("assertion-retraction-observed", &[observer, owner], Some(embedded(value)?))
        }
        crate::testbed::nucleus::CoreEvent::FacetCreated {
            facet_id,
            actor,
            parent,
        } => texts_record("facet-created", &[facet_id, actor, parent.as_deref().unwrap_or("")], None),
        crate::testbed::nucleus::CoreEvent::FacetStopped { facet_id } => {
            texts_record("facet-stopped", &[facet_id], None)
        }
        crate::testbed::nucleus::CoreEvent::FacetStopHandlerRan { facet_id, handler_ref } => {
            texts_record("facet-stop-handler-ran", &[facet_id, handler_ref], None)
        }
        crate::testbed::nucleus::CoreEvent::EffectRequest {
            effect,
            actor,
            sequence,
            upper,
        } => crate::codec::record("effect-request", effect_fields(effect, actor, *sequence, *upper)),
        crate::testbed::nucleus::CoreEvent::EffectResponse {
            effect,
            actor,
            sequence,
            upper,
            value,
        } => {
            let mut fields = effect_fields(effect, actor, *sequence, *upper);
            fields.push(crate::codec::u64_value(*value));
            crate::codec::record("effect-response", fields)
        }
        crate::testbed::nucleus::CoreEvent::AdmissionDecision { request, decision } => {
            admission_decision_event_value(request, decision)?
        }
        crate::testbed::nucleus::CoreEvent::TurnRolledBack { actor, reason } => {
            texts_record("turn-rolled-back", &[actor, reason], None)
        }
        crate::testbed::nucleus::CoreEvent::TurnCommitted { actor, cause, .. } => {
            crate::codec::record("turn-committed", vec![
                crate::codec::string(actor),
                crate::codec::iovalue_from_packed(&cause.to_value())?,
            ])
        }
    })
}

/// Record of string fields in order, optionally followed by one embedded value.
fn texts_record(label: &'static str, texts: &[&str], tail: Option<preserves::IOValue>) -> preserves::IOValue {
    // `chain` reports an exact size hint, so `collect` allocates the field vector once.
    let fields = texts.iter().map(crate::codec::string).chain(tail).collect();
    crate::codec::record(label, fields)
}

fn effect_fields(
    effect: &crate::testbed::nucleus::CoreEffect,
    actor: &str,
    sequence: u64,
    upper: Option<u64>,
) -> Vec<preserves::IOValue> {
    let mut fields = vec![
        crate::codec::string(effect_name(effect)),
        crate::codec::string(actor),
        crate::codec::u64_value(sequence),
    ];
    fields.extend(upper.map(crate::codec::u64_value));
    fields
}

fn admission_decision_event_value(
    request: &crate::testbed::nucleus::AdmissionRequest,
    decision: &crate::engine::AdmissionDecision,
) -> Result<preserves::IOValue> {
    Ok(crate::codec::record("admission-decision-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_ADMISSION_DECISION_SCHEMA),
        admission_request_value(request)?,
        crate::codec::record("decision", vec![
            crate::codec::string(decision.status()),
            crate::codec::string(decision.reason()),
        ]),
    ]))
}

pub fn admission_decision_event_value_with_authority(
    request: &crate::testbed::nucleus::AdmissionRequest,
    authority: &super::super::observed::AdmissionAuthorityEvidence,
    decision: &crate::engine::AdmissionDecision,
) -> Result<preserves::IOValue> {
    Ok(crate::codec::record("admission-decision-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_ADMISSION_DECISION_SCHEMA),
        admission_request_value(request)?,
        admission_authority_value(authority),
        crate::codec::record("decision", vec![
            crate::codec::string(decision.status()),
            crate::codec::string(decision.reason()),
        ]),
    ]))
}

pub(in super::super) fn admission_authority_value(
    authority: &super::super::observed::AdmissionAuthorityEvidence,
) -> preserves::IOValue {
    crate::codec::record("authority", vec![
        crate::codec::record("source", vec![crate::codec::string(&authority.source)]),
        crate::codec::record("capability-ref", vec![crate::codec::string(&authority.capability_ref)]),
        crate::codec::record("authorized", vec![crate::codec::bool_value(authority.authorized)]),
        optional_string_value(authority.grant_ref.as_deref()),
        crate::codec::record("request-ref", vec![crate::codec::string(&authority.request_ref)]),
        crate::codec::record("ucan-proofset-ref", vec![crate::codec::string(&authority.proofset_ref)]),
        authority_ref_sequence("ucan-verification-receipt-refs", &authority.ucan_verification_receipt_refs),
        authority_ref_sequence("derived-grant-refs", &authority.derived_grant_refs),
        crate::codec::record("basalt-enforcement-receipt-ref", vec![crate::codec::string(
            &authority.basalt_enforcement_receipt_ref,
        )]),
        crate::codec::record("basalt-enforcement-receipt", vec![authority.basalt_enforcement_receipt_value.clone()]),
    ])
}

fn authority_ref_sequence(label: &'static str, refs: &[String]) -> preserves::IOValue {
    crate::codec::record(label, vec![crate::codec::sequence(refs.iter().map(crate::codec::string).collect())])
}

pub(in super::super) fn admission_request_value(
    request: &crate::testbed::nucleus::AdmissionRequest,
) -> Result<preserves::IOValue> {
    Ok(crate::codec::record("request", vec![
        crate::codec::string(&request.actor),
        crate::codec::string(request.action.as_str()),
        optional_string_value(request.target.as_deref()),
        optional_runtime_value(request.value.as_ref())?,
        optional_u64_value(request.upper),
    ]))
}

pub(in super::super) fn optional_string_value(value: Option<&str>) -> preserves::IOValue {
    value.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |value| crate::codec::record("some", vec![crate::codec::string(value)]),
    )
}

fn optional_runtime_value(value: Option<&crate::testbed::nucleus::RuntimeValue>) -> Result<preserves::IOValue> {
    Ok(match value {
        None => crate::codec::record("none", Vec::new()),
        Some(value) => crate::codec::record("some", vec![embedded(value)?]),
    })
}

fn optional_u64_value(value: Option<u64>) -> preserves::IOValue {
    value.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |value| crate::codec::record("some", vec![crate::codec::u64_value(value)]),
    )
}

pub fn snapshot_value(snapshot: &crate::testbed::nucleus::RuntimeSnapshot) -> Result<preserves::IOValue> {
    Ok(crate::codec::record("runtime-state-v1", vec![
        crate::codec::u64_value(snapshot.logical_time),
        crate::codec::u64_value(snapshot.rng_state),
        crate::codec::u64_value(snapshot.effect_sequence),
        tuple_set("messages", &snapshot.messages, |message| {
            Ok(crate::codec::record("message", vec![
                crate::codec::string(&message.from),
                crate::codec::string(&message.to),
                embedded(&message.body)?,
            ]))
        })?,
        tuple_set("assertions", &snapshot.assertions, |assertion| {
            Ok(crate::codec::record("assertion", vec![
                crate::codec::string(&assertion.actor),
                embedded(&assertion.value)?,
            ]))
        })?,
        tuple_set("observers", &snapshot.observers, |observer| {
            Ok(crate::codec::record("observer", vec![
                crate::codec::string(&observer.actor),
                embedded(&observer.pattern)?,
            ]))
        })?,
    ]))
}

pub fn observation_value(
    index: u64,
    step_ref: String,
    before_state_hash: String,
    after_state_hash: String,
    events: Vec<preserves::IOValue>,
) -> crate::failures::Result<preserves::IOValue> {
    let mut event_refs = Vec::with_capacity(events.len());
    for event in &events {
        event_refs.push(crate::codec::canonical_hash(event)?);
    }
    let mut event_ref_values: Vec<preserves::IOValue> = Vec::with_capacity(event_refs.len());
    for reference in event_refs {
        event_ref_values.push(crate::codec::string(reference));
    }
    Ok(crate::codec::record("turn-observation-v1", vec![
        crate::codec::string(crate::codec::HARNESS_OBSERVATION_SCHEMA),
        crate::codec::u64_value(index),
        crate::codec::string(step_ref),
        crate::codec::string(before_state_hash),
        crate::codec::string(after_state_hash),
        crate::codec::record("event-refs", vec![crate::codec::sequence(event_ref_values)]),
        crate::codec::sequence(events),
    ]))
}

fn tuple_set<T, F>(
    label: &'static str,
    values: &std::collections::BTreeSet<T>,
    render: F,
) -> Result<preserves::IOValue>
where
    F: FnMut(&T) -> Result<preserves::IOValue>,
{
    let rendered = values.iter().map(render).collect::<Result<Vec<_>>>()?;
    Ok(crate::codec::record(label, vec![crate::codec::sequence(rendered)]))
}

fn effect_name(effect: &crate::testbed::nucleus::CoreEffect) -> &'static str {
    match effect {
        crate::testbed::nucleus::CoreEffect::Clock => "clock",
        crate::testbed::nucleus::CoreEffect::Random => "random",
    }
}
