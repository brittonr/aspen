use super::*;

#[derive(Debug, Clone)]
pub struct ObjectPublication {
    pub manifest: ContentManifestDescriptor,
    pub keys: Vec<String>,
    pub backend_hint_ref: String,
}

#[derive(Debug, Clone)]
pub struct ObjectExecution {
    pub state: Artifact<ContentPartialState>,
    pub events: Vec<Artifact<ContentEvent>>,
    pub verified_chunks: Vec<VerifiedChunkPayload>,
    pub backend_hint_ref: String,
}

/// Publishes every verified chunk under one locator key and returns the ordered key set.
pub async fn publish_object_chunks(
    profile: &ContentAdapterProfile,
    root: &crate::blocks::CapabilityChunkRoot,
    manifest_ref: &str,
    client: &mut CachedClient,
    key_prefix: &str,
) -> crate::failures::Result<ObjectPublication> {
    if profile.class != ContentAdapterClass::ObjectStorage {
        return Err(crate::failures::Failure::invalid_harness(
            "object-storage publication requires an object-storage adapter profile",
        ));
    }
    validate_key_prefix(key_prefix)?;
    let issues = validate_content_profile(profile);
    if !issues.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!("object-storage profile denied: {issues:?}")));
    }
    let source_manifest = crate::blocks::read_manifest_with_root(root, manifest_ref)?;
    let manifest = manifest_descriptor(&source_manifest);
    let issues = validate_manifest_descriptor(&manifest);
    if !issues.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!("object-storage manifest denied: {issues:?}")));
    }
    if manifest.total_length_bytes > profile.bounds.max_total_bytes
        || manifest.chunks.len() > profile.bounds.max_chunk_count
    {
        return Err(crate::failures::Failure::invalid_harness("object-storage publication exceeds adapter bounds"));
    }
    let chunk_size = usize::try_from(source_manifest.chunk_size_bytes)
        .map_err(|_| crate::failures::Failure::invalid_harness("object-storage chunk size does not fit usize"))?;
    let mut keys = Vec::with_capacity(source_manifest.chunks.len());
    for chunk in &source_manifest.chunks {
        let bytes = crate::blocks::read_verified_chunk(root, chunk, chunk_size)?;
        let object_ref = crate::codec::content_ref_from_bytes(&bytes);
        let key = format!("{key_prefix}/{}", object_ref.trim_start_matches("blake3:"));
        client.put(&key, &bytes).await?;
        keys.push(key);
    }
    let backend_hint_ref = backend_hint_ref(ContentAdapterClass::ObjectStorage, key_prefix)?;
    Ok(ObjectPublication {
        manifest,
        keys,
        backend_hint_ref,
    })
}

pub struct FetchInput<'a> {
    pub profile: &'a ContentAdapterProfile,
    pub publication: &'a ObjectPublication,
    pub command: &'a ContentCommand,
    pub generation: u64,
    pub retained: Option<&'a ContentPartialState>,
}

pub async fn fetch_object_chunks(
    input: FetchInput<'_>,
    client: &mut CachedClient,
) -> crate::failures::Result<ObjectExecution> {
    let FetchInput {
        profile,
        publication,
        command,
        generation,
        retained,
    } = input;
    if profile.class != ContentAdapterClass::ObjectStorage {
        return Err(crate::failures::Failure::invalid_harness(
            "object-storage fetch requires an object-storage adapter profile",
        ));
    }
    if !matches!(command.operation, ContentOperation::Get | ContentOperation::Export)
        || publication.keys.len() != publication.manifest.chunks.len()
    {
        return Err(crate::failures::Failure::invalid_harness(
            "object fetch requires get/export and complete locators",
        ));
    }
    let preflight = preflight_content_operation(profile, &publication.manifest, command, 0, 0);
    if preflight.terminal != ContentTerminal::Accepted || !preflight.issues.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "object-storage preflight denied: {:?}",
            preflight.issues
        )));
    }
    let mut state =
        begin_partial_state(profile, &publication.manifest, command, generation, retained).map_err(|issues| {
            crate::failures::Failure::invalid_harness(format!("object-storage partial state denied: {issues:?}"))
        })?;
    let mut events = Vec::with_capacity(publication.keys.len());
    let mut verified_chunks = Vec::with_capacity(publication.keys.len());
    let resume_position = state.verified_chunk_refs.len();
    for (position, key) in publication.keys.iter().enumerate().skip(resume_position) {
        let Some(descriptor) = publication.manifest.chunks.get(position) else {
            return terminate(profile, publication, command, state, events, verified_chunks);
        };
        let chunk_size = usize::try_from(publication.manifest.chunk_size_bytes)
            .map_err(|_| crate::failures::Failure::invalid_harness("object-storage chunk size does not fit usize"))?;
        let bytes = match client.get_chunk(key, &descriptor.chunk_ref, chunk_size, descriptor.length_bytes).await {
            Ok(bytes) => bytes,
            Err(failure) => {
                state =
                    classify_content_failure(profile, &state, failure, UNACKNOWLEDGED_PUT).map_err(transition_error)?;
                return terminate(profile, publication, command, state, events, verified_chunks);
            }
        };
        if bytes.len() as u64 != descriptor.length_bytes
            || crate::blocks::hash_chunk(&bytes, chunk_size) != descriptor.chunk_ref
        {
            state = classify_content_failure(
                profile,
                &state,
                if bytes.len() as u64 != descriptor.length_bytes {
                    ContentFailure::TruncatedChunk
                } else {
                    ContentFailure::CorruptChunk
                },
                UNACKNOWLEDGED_PUT,
            )
            .map_err(transition_error)?;
            return terminate(profile, publication, command, state, events, verified_chunks);
        }
        let observed_length = u64::try_from(bytes.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("object-storage chunk length does not fit u64"))?;
        let observation = ContentChunkObservation {
            operation_ref: command.operation_ref.clone(),
            manifest_ref: publication.manifest.manifest_ref.clone(),
            sequence: next_sequence(&state)?,
            chunk_ref: descriptor.chunk_ref.clone(),
            position: descriptor.position,
            observed_content_ref: crate::blocks::hash_chunk(&bytes, chunk_size),
            observed_length_bytes: observed_length,
        };
        match apply_chunk_observation(profile, &publication.manifest, &state, &observation) {
            Ok(next) => {
                state = next;
                client.cache_verified(&bytes)?;
                events.push(bind_event(
                    profile,
                    &event(EventInput {
                        command,
                        sequence: observation.sequence,
                        terminal: state.terminal,
                        chunk_ref: Some(descriptor.chunk_ref.clone()),
                        observed_bytes: observed_length,
                        failure: None,
                        evidence_refs: &publication.manifest.evidence_refs,
                    }),
                )?);
                verified_chunks.push(VerifiedChunkPayload {
                    chunk_ref: descriptor.chunk_ref.clone(),
                    position: descriptor.position,
                    bytes,
                });
            }
            Err(issues) => {
                state = classify_content_failure(profile, &state, failure_from_issues(&issues), UNACKNOWLEDGED_PUT)
                    .map_err(transition_error)?;
                return terminate(profile, publication, command, state, events, verified_chunks);
            }
        }
    }
    if state.terminal == ContentTerminal::Verified {
        events.push(terminal_event(profile, publication, command, &state)?);
    }
    finish(profile, publication, state, events, verified_chunks)
}

pub(super) fn terminate(
    profile: &ContentAdapterProfile,
    publication: &ObjectPublication,
    command: &ContentCommand,
    state: ContentPartialState,
    mut events: Vec<Artifact<ContentEvent>>,
    verified_chunks: Vec<VerifiedChunkPayload>,
) -> crate::failures::Result<ObjectExecution> {
    events.push(terminal_event(profile, publication, command, &state)?);
    finish(profile, publication, state, events, verified_chunks)
}

fn finish(
    profile: &ContentAdapterProfile,
    publication: &ObjectPublication,
    state: ContentPartialState,
    events: Vec<Artifact<ContentEvent>>,
    verified_chunks: Vec<VerifiedChunkPayload>,
) -> crate::failures::Result<ObjectExecution> {
    Ok(ObjectExecution {
        state: partial_state(profile, &publication.manifest, &state)?,
        events,
        verified_chunks,
        backend_hint_ref: publication.backend_hint_ref.clone(),
    })
}

fn terminal_event(
    profile: &ContentAdapterProfile,
    publication: &ObjectPublication,
    command: &ContentCommand,
    state: &ContentPartialState,
) -> crate::failures::Result<Artifact<ContentEvent>> {
    bind_event(
        profile,
        &event(EventInput {
            command,
            sequence: state
                .last_sequence
                .ok_or_else(|| crate::failures::Failure::invalid_harness("terminal state lacks sequence"))?,
            terminal: state.terminal,
            chunk_ref: None,
            observed_bytes: 0,
            failure: state.failure,
            evidence_refs: &publication.manifest.evidence_refs,
        }),
    )
}

pub(super) fn next_sequence(state: &ContentPartialState) -> crate::failures::Result<u64> {
    state
        .last_sequence
        .map_or(Some(0), |sequence| sequence.checked_add(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("object-storage event sequence overflow"))
}

pub(super) fn transition_error(issue: ContentIssue) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("object-storage transition denied: {issue:?}"))
}

fn validate_key_prefix(prefix: &str) -> crate::failures::Result<()> {
    if prefix.is_empty()
        || prefix.starts_with('/')
        || prefix.contains("..")
        || !prefix.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/'))
    {
        return Err(crate::failures::Failure::invalid_harness("object-storage key prefix is not bounded"));
    }
    Ok(())
}

fn backend_hint_ref(class: ContentAdapterClass, label: &str) -> crate::failures::Result<String> {
    Ok(crate::codec::content_ref_from_bytes(format!("{}\0{label}", class.as_str()).as_bytes()))
}
