use super::*;

pub(super) fn replay_recorded_state(data: &RecordedSessionData) -> Result<RuntimeState> {
    if data.observations.is_empty() || data.observations.len() > MAX_RECORDED_OBSERVATIONS {
        return Err(recorded_error("missing or oversized observation history"));
    }
    let binding = canonical_hash(&record("remote-recorded-session-binding-v1", vec![
        string(&data.sender),
        string(&data.receiver),
        string(&data.topic),
        u64_value(data.generation),
        string(&data.sender_identity),
        string(&data.receiver_identity),
    ]))?;
    if binding != data.session_ref {
        return Err(recorded_error("session identity binding mismatch"));
    }
    let mut state = RuntimeState::new(0);
    let owner = format!("recorded-session:{}", data.session_ref);
    let mut predecessor = data.session_ref.clone();
    let mut is_closed = false;
    for (index, observation) in data.observations.iter().enumerate() {
        if is_closed || observation.sequence != index as u64 || observation.predecessor != predecessor {
            return Err(recorded_error("closed history, sequence gap, or predecessor mismatch"));
        }
        let value = observation_value(data, observation)?;
        if canonical_hash(&value)? != observation.observation_ref {
            return Err(recorded_error("observation hash mismatch"));
        }
        let payload = parse_canonical_bytes(&observation.payload)?;
        if index == 0 && observation.operation != "open" {
            return Err(recorded_error("history does not start with receiver admission"));
        }
        is_closed = apply_recorded_observation(&mut state, data, &owner, &ObservationStep {
            index,
            observation,
            payload: &payload,
        })?;
        predecessor = observation.observation_ref.clone();
    }
    if is_closed != data.closed {
        return Err(recorded_error("close marker mismatch"));
    }
    debug_assert_eq!(binding, data.session_ref);
    debug_assert_eq!(is_closed, data.closed);
    Ok(state)
}

struct ObservationStep<'a> {
    index: usize,
    observation: &'a RecordedObservation,
    payload: &'a IoValue,
}

fn apply_recorded_observation(
    state: &mut RuntimeState,
    data: &RecordedSessionData,
    owner: &str,
    step: &ObservationStep<'_>,
) -> Result<bool> {
    match step.observation.operation.as_str() {
        "open" if step.index == 0 => Ok(false),
        "assert" => {
            semantic_payload_references(step.payload)?;
            state.apply_step_with_predicate_receipt(&RuntimeStep::Assert {
                actor: owner.to_owned(),
                value: crate::engine::runtime_value(step.payload)?,
            })?;
            Ok(false)
        }
        "retract" => {
            state.apply_step_with_predicate_receipt(&RuntimeStep::Retract {
                actor: owner.to_owned(),
                value: crate::engine::runtime_value(step.payload)?,
            })?;
            Ok(false)
        }
        "message" => {
            let introduced = IntroducedReferences::derive(state, owner, &[
                data.sender_identity.clone(),
                data.receiver_identity.clone(),
                data.session_ref.clone(),
            ]);
            let unknown = introduced.unknown(&message_references(step.payload, &step.observation.content_refs)?);
            if !unknown.is_empty() {
                return Err(recorded_error(format!(
                    "unintroduced references in committed message: {}",
                    unknown.join(", ")
                )));
            }
            state.apply_step_with_predicate_receipt(&RuntimeStep::Send {
                from: owner.to_owned(),
                to: format!("{}:inbox", data.receiver),
                body: crate::engine::runtime_value(step.payload)?,
            })?;
            Ok(false)
        }
        "observe" => {
            state.apply_step_with_predicate_receipt(&RuntimeStep::Observe {
                actor: owner.to_owned(),
                pattern: crate::engine::runtime_value(step.payload)?,
            })?;
            Ok(false)
        }
        "close" => {
            state.cleanup_actor_scope(owner);
            Ok(true)
        }
        _ => Err(recorded_error("invalid observation transition")),
    }
}

pub(in super::super) fn replay_recorded(data: &RecordedSessionData) -> Result<IntroducedReferences> {
    let state = replay_recorded_state(data)?;
    if data.closed {
        return Ok(IntroducedReferences::default());
    }
    Ok(IntroducedReferences::derive(&state, &format!("recorded-session:{}", data.session_ref), &[
        data.sender_identity.clone(),
        data.receiver_identity.clone(),
        data.session_ref.clone(),
    ]))
}

pub(in super::super) fn decode_recorded(bytes: &[u8]) -> Result<RecordedSessionData> {
    if bytes.len() > MAX_RECORDED_SESSION_BYTES {
        return Err(recorded_error("recording byte bound exceeded"));
    }
    serde_json::from_slice(bytes).map_err(recorded_error)
}

pub(in super::super) fn encode_recorded(data: &RecordedSessionData) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(data).map_err(recorded_error)?;
    let max_bytes = if data.closed {
        MAX_RECORDED_SESSION_BYTES
    } else {
        MAX_RECORDED_SESSION_BYTES - RECORDED_CLOSE_RESERVE_BYTES
    };
    if bytes.len() > max_bytes {
        return Err(recorded_error("recording byte bound exceeded"));
    }
    Ok(bytes)
}

pub(in super::super) fn append_recorded(
    data: &mut RecordedSessionData,
    operation: &str,
    payload: &IoValue,
    content_refs: &[String],
    source_envelope_ref: Option<&str>,
) -> Result<RecordedSessionCommit> {
    let max_observations = if operation == "close" {
        MAX_RECORDED_OBSERVATIONS
    } else {
        MAX_RECORDED_OBSERVATIONS - 1
    };
    if data.observations.len() >= max_observations {
        return Err(recorded_error("observation bound exceeded"));
    }
    let mut observation = RecordedObservation {
        sequence: data.observations.len() as u64,
        predecessor: data
            .observations
            .last()
            .map_or_else(|| data.session_ref.clone(), |prior| prior.observation_ref.clone()),
        operation: operation.to_owned(),
        payload: canonical_bytes(payload)?,
        observation_ref: String::new(),
        content_refs: content_refs.to_vec(),
        source_envelope_ref: source_envelope_ref.map(str::to_owned),
    };
    let receipt_value = observation_value(data, &observation)?;
    observation.observation_ref = canonical_hash(&receipt_value)?;
    let observation_ref = observation.observation_ref.clone();
    data.observations.push(observation);
    data.closed = operation == "close";
    let state_ref = replay_recorded_state(data)?.snapshot().snapshot_ref();
    let receipt_value = record("remote-recorded-session-commit-v1", vec![receipt_value, string(state_ref)]);
    debug_assert!(!observation_ref.is_empty());
    debug_assert!(data.observations.len() <= MAX_RECORDED_OBSERVATIONS);
    Ok(RecordedSessionCommit {
        session_ref: data.session_ref.clone(),
        generation: data.generation,
        observation_ref,
        receipt_value,
    })
}
