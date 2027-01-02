use molten_core::content_store_adapter::*;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    CorruptAt(usize),
    TruncateAt(usize),
    CancelAt(usize),
    DisconnectAt(usize),
    CapacityExceeded,
    LatencyTicks(u64),
    ProviderThrottleAt(usize),
    TornPutAt(usize),
    MultipartAbortAt(usize),
}

pub(super) const UNACKNOWLEDGED_PUT: ContentFailureContext = ContentFailureContext {
    remote_put_acknowledged: false,
};
pub(super) const ACKNOWLEDGED_PUT: ContentFailureContext = ContentFailureContext {
    remote_put_acknowledged: true,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelExecution {
    pub state: Artifact<ContentPartialState>,
    pub events: Vec<Artifact<ContentEvent>>,
    pub verified_chunks: Vec<VerifiedChunkPayload>,
}

/// The profile, manifest, command, generation, retained state, chunks, and fault of one simulated
/// stream.
#[derive(Clone, Copy)]
pub struct SimulatedStreamInput<'a> {
    pub profile: &'a ContentAdapterProfile,
    pub manifest: &'a ContentManifestDescriptor,
    pub command: &'a ContentCommand,
    pub generation: u64,
    pub retained: Option<&'a ContentPartialState>,
    pub chunks: &'a std::collections::BTreeMap<String, Vec<u8>>,
    pub fault: Option<Fault>,
}

// r[impl molten.content_store_adapter.partial_state]
// r[impl molten.content_store_adapter.live_sim_conformance]
pub fn execute_simulated_stream(input: SimulatedStreamInput<'_>) -> crate::failures::Result<ModelExecution> {
    if matches!(input.fault, Some(Fault::TornPutAt(_) | Fault::MultipartAbortAt(_))) {
        return Err(crate::failures::Failure::invalid_harness("put-only fault requires the put simulator"));
    }
    let state = match begin_simulated_state(input)? {
        std::ops::ControlFlow::Continue(state) => state,
        std::ops::ControlFlow::Break(execution) => return Ok(execution),
    };
    observe_simulated_chunks(input, state)
}

fn observe_simulated_chunks(
    input: SimulatedStreamInput<'_>,
    mut state: ContentPartialState,
) -> crate::failures::Result<ModelExecution> {
    let profile = input.profile;
    let manifest = input.manifest;
    let fault = input.fault;
    let resume_position = state.verified_chunk_refs.len();
    // Every remaining chunk adds at most one event and one verified chunk before the loop ends.
    let remaining_chunks = manifest.chunks.len().saturating_sub(resume_position);
    let mut events = Vec::with_capacity(remaining_chunks);
    let mut verified_chunks = Vec::with_capacity(remaining_chunks);
    for descriptor in manifest.chunks.iter().skip(resume_position) {
        if fault == Some(Fault::CancelAt(descriptor.position)) {
            state = cancel_content_operation(profile, &state).map_err(transition_error)?;
            events.push(terminal_stream_event(input, &state, None, None)?);
            break;
        }
        if fault == Some(Fault::DisconnectAt(descriptor.position)) {
            state =
                classify_content_failure(profile, &state, ContentFailure::TransportDisconnected, UNACKNOWLEDGED_PUT)
                    .map_err(transition_error)?;
            events.push(terminal_stream_event(input, &state, None, state.failure)?);
            break;
        }
        if fault == Some(Fault::ProviderThrottleAt(descriptor.position)) {
            state = classify_content_failure(profile, &state, ContentFailure::ProviderThrottle, UNACKNOWLEDGED_PUT)
                .map_err(transition_error)?;
            events.push(terminal_stream_event(input, &state, None, state.failure)?);
            break;
        }
        let (bytes, observation) = simulated_chunk_observation(input, descriptor, &state)?;
        match apply_chunk_observation(profile, manifest, &state, &observation) {
            Ok(next) => {
                state = next;
                verified_chunks.push(VerifiedChunkPayload {
                    chunk_ref: descriptor.chunk_ref.clone(),
                    position: descriptor.position,
                    bytes: bytes.clone(),
                });
                events.push(observed_stream_event(input, descriptor, &observation, state.terminal)?);
            }
            Err(issues) => {
                let failure = failure_from_issues(&issues);
                state =
                    classify_content_failure(profile, &state, failure, UNACKNOWLEDGED_PUT).map_err(transition_error)?;
                events.push(terminal_stream_event(input, &state, Some(descriptor.chunk_ref.clone()), Some(failure))?);
                break;
            }
        }
    }
    let state = partial_state(profile, manifest, &state)?;
    debug_assert!(verified_chunks.len() <= remaining_chunks);
    debug_assert!(events.len() <= remaining_chunks);
    Ok(ModelExecution {
        state,
        events,
        verified_chunks,
    })
}

fn observed_stream_event(
    input: SimulatedStreamInput<'_>,
    descriptor: &ContentChunkDescriptor,
    observation: &ContentChunkObservation,
    terminal: ContentTerminal,
) -> crate::failures::Result<Artifact<ContentEvent>> {
    bind_event(
        input.profile,
        &event(EventInput {
            command: input.command,
            sequence: observation.sequence,
            terminal,
            chunk_ref: Some(descriptor.chunk_ref.clone()),
            observed_bytes: observation.observed_length_bytes,
            failure: None,
            evidence_refs: &input.manifest.evidence_refs,
        }),
    )
}

/// Admits the simulation and begins its partial state, or finishes early for an overload or a
/// latency fault past the command deadline.
pub(super) fn begin_simulated_state(
    input: SimulatedStreamInput<'_>,
) -> crate::failures::Result<std::ops::ControlFlow<ModelExecution, ContentPartialState>> {
    if input.profile.class != ContentAdapterClass::DeterministicSimulation {
        return Err(crate::failures::Failure::invalid_harness(
            "simulation execution requires deterministic simulation profile",
        ));
    }
    let backlog = ContentBacklog {
        active_operations: 0,
        queued_bytes: 0,
    };
    let preflight = preflight_content_operation(input.profile, input.manifest, input.command, backlog);
    if preflight.terminal != ContentTerminal::Accepted || !preflight.issues.is_empty() {
        let msg = format!("simulation preflight denied: {:?}", preflight.issues);
        return Err(crate::failures::Failure::invalid_harness(msg));
    }
    let state = begin_partial_state(input.profile, input.manifest, input.command, input.generation, input.retained)
        .map_err(|issues| {
            crate::failures::Failure::invalid_harness(format!("simulation partial state denied: {issues:?}"))
        })?;
    if input.fault == Some(Fault::CapacityExceeded) {
        let state = classify_content_failure(input.profile, &state, ContentFailure::Overload, UNACKNOWLEDGED_PUT)
            .map_err(transition_error)?;
        return terminal_execution(input.profile, input.manifest, input.command, state)
            .map(std::ops::ControlFlow::Break);
    }
    if let Some(Fault::LatencyTicks(latency)) = input.fault {
        let completion_tick = input
            .command
            .submitted_tick
            .checked_add(latency)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("simulation latency overflow"))?;
        if completion_tick > input.command.deadline_tick {
            let state = classify_content_failure(input.profile, &state, ContentFailure::Timeout, UNACKNOWLEDGED_PUT)
                .map_err(transition_error)?;
            return terminal_execution(input.profile, input.manifest, input.command, state)
                .map(std::ops::ControlFlow::Break);
        }
    }
    debug_assert_eq!(input.profile.class, ContentAdapterClass::DeterministicSimulation);
    debug_assert_eq!(preflight.terminal, ContentTerminal::Accepted);
    Ok(std::ops::ControlFlow::Continue(state))
}

/// The terminal event after a cancellation, disconnect, or failed chunk, carrying no observed
/// bytes.
pub(super) fn terminal_stream_event(
    input: SimulatedStreamInput<'_>,
    state: &ContentPartialState,
    chunk_ref: Option<String>,
    failure: Option<ContentFailure>,
) -> crate::failures::Result<Artifact<ContentEvent>> {
    bind_event(
        input.profile,
        &event(EventInput {
            command: input.command,
            sequence: terminal_sequence(state)?,
            terminal: state.terminal,
            chunk_ref,
            observed_bytes: 0,
            failure,
            evidence_refs: &input.manifest.evidence_refs,
        }),
    )
}

/// The scripted chunk bytes and their observation, with the configured corruption or truncation
/// fault applied.
pub(super) fn simulated_chunk_observation<'a>(
    input: SimulatedStreamInput<'a>,
    descriptor: &ContentChunkDescriptor,
    state: &ContentPartialState,
) -> crate::failures::Result<(&'a Vec<u8>, ContentChunkObservation)> {
    let SimulatedStreamInput {
        manifest,
        command,
        chunks,
        fault,
        ..
    } = input;
    let bytes = chunks.get(&descriptor.chunk_ref).ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!("simulation lacks chunk {}", descriptor.chunk_ref))
    })?;
    let manifest_chunk_size_bytes = usize::try_from(manifest.chunk_size_bytes)
        .map_err(|_| crate::failures::Failure::invalid_harness("simulation chunk size does not fit usize"))?;
    let mut observed_ref = crate::blocks::hash_chunk(bytes, manifest_chunk_size_bytes);
    let mut observed_length_bytes = u64::try_from(bytes.len())
        .map_err(|_| crate::failures::Failure::invalid_harness("simulation chunk length does not fit u64"))?;
    if fault == Some(Fault::CorruptAt(descriptor.position)) {
        observed_ref = crate::codec::content_ref_from_bytes(b"deterministic-corruption");
    }
    if fault == Some(Fault::TruncateAt(descriptor.position)) {
        observed_length_bytes = observed_length_bytes.saturating_sub(1);
    }
    let sequence = next_sequence(state)?;
    debug_assert!(!observed_ref.is_empty());
    debug_assert_eq!(state.manifest_ref, manifest.manifest_ref);
    Ok((bytes, ContentChunkObservation {
        operation_ref: command.operation_ref.clone(),
        manifest_ref: manifest.manifest_ref.clone(),
        sequence,
        chunk_ref: descriptor.chunk_ref.clone(),
        position: descriptor.position,
        observed_content_ref: observed_ref,
        observed_length_bytes,
    }))
}

fn terminal_execution(
    profile: &ContentAdapterProfile,
    manifest: &ContentManifestDescriptor,
    command: &ContentCommand,
    state: ContentPartialState,
) -> crate::failures::Result<ModelExecution> {
    let ev = event(EventInput {
        command,
        sequence: terminal_sequence(&state)?,
        terminal: state.terminal,
        chunk_ref: None,
        observed_bytes: 0,
        failure: state.failure,
        evidence_refs: &manifest.evidence_refs,
    });
    Ok(ModelExecution {
        state: partial_state(profile, manifest, &state)?,
        events: vec![bind_event(profile, &ev)?],
        verified_chunks: Vec::new(),
    })
}

pub(super) fn failure_from_issues(issues: &[ContentIssue]) -> ContentFailure {
    if issues.iter().any(|issue| matches!(issue, ContentIssue::CorruptChunk(_))) {
        ContentFailure::CorruptChunk
    } else if issues.iter().any(|issue| matches!(issue, ContentIssue::TruncatedChunk(_))) {
        ContentFailure::TruncatedChunk
    } else if issues.iter().any(|issue| matches!(issue, ContentIssue::ReorderedChunk(_))) {
        ContentFailure::ReorderedChunk
    } else {
        ContentFailure::AdapterFailure
    }
}

fn terminal_sequence(state: &ContentPartialState) -> crate::failures::Result<u64> {
    state
        .last_sequence
        .ok_or_else(|| crate::failures::Failure::invalid_harness("terminal simulation state lacks event sequence"))
}

pub(super) fn transition_error(issue: ContentIssue) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("simulation transition denied: {issue:?}"))
}

fn next_sequence(state: &ContentPartialState) -> crate::failures::Result<u64> {
    state
        .last_sequence
        .map_or(Some(0), |sequence| sequence.checked_add(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("simulation event sequence overflow"))
}
