use molten_core::content_store_adapter::*;

use super::*;

pub fn profile(
    profile_id: &str,
    profile_ref: String,
    class: ContentAdapterClass,
    bounds: ContentResourceBounds,
    evidence_refs: Vec<String>,
) -> crate::failures::Result<ContentAdapterProfile> {
    let capabilities = match class {
        ContentAdapterClass::CapabilityLocal | ContentAdapterClass::RedbIndexed => vec![
            ContentCapability::StreamingPut,
            ContentCapability::StreamingGet,
            ContentCapability::VerifiedRange,
            ContentCapability::Availability,
            ContentCapability::Import,
            ContentCapability::Export,
            ContentCapability::Protection,
            ContentCapability::DurableCompletion,
        ],
        ContentAdapterClass::IrohBlobs => vec![
            ContentCapability::StreamingGet,
            ContentCapability::Availability,
            ContentCapability::Import,
            ContentCapability::Export,
            ContentCapability::Protection,
        ],
        ContentAdapterClass::ObjectStorage => vec![
            ContentCapability::StreamingPut,
            ContentCapability::StreamingGet,
            ContentCapability::Availability,
            ContentCapability::Import,
            ContentCapability::Export,
            ContentCapability::Protection,
            ContentCapability::DurableCompletion,
        ],
        ContentAdapterClass::DeterministicSimulation => vec![
            ContentCapability::StreamingPut,
            ContentCapability::StreamingGet,
            ContentCapability::VerifiedRange,
            ContentCapability::Availability,
            ContentCapability::Import,
            ContentCapability::Export,
            ContentCapability::Protection,
            ContentCapability::DurableCompletion,
        ],
    };
    let mut evidence_refs = evidence_refs;
    evidence_refs.sort();
    evidence_refs.dedup();
    let profile = ContentAdapterProfile {
        schema: CONTENT_ADAPTER_PROFILE_SCHEMA.to_string(),
        profile_id: profile_id.to_string(),
        profile_ref,
        class,
        capabilities,
        bounds,
        supported_transforms: vec!["identity".to_string()],
        evidence_refs,
        non_claims: REQUIRED_CONTENT_NON_CLAIMS.to_vec(),
    };
    let issues = validate_content_profile(&profile);
    if issues.is_empty() {
        debug_assert!(!profile.capabilities.is_empty());
        debug_assert!(!profile.non_claims.is_empty());
        Ok(profile)
    } else {
        Err(crate::failures::Failure::invalid_harness(format!("content adapter profile denied: {issues:?}")))
    }
}

pub struct CommandInput<'a> {
    pub operation_ref: String,
    pub operation: ContentOperation,
    pub manifest: &'a ContentManifestDescriptor,
    pub range: Option<ContentRange>,
    pub submitted_tick: u64,
    pub deadline_tick: u64,
    pub retry_count: u32,
    pub cancelled: bool,
    pub policy_refs: Vec<String>,
}

pub fn command(profile: &ContentAdapterProfile, input: CommandInput<'_>) -> crate::failures::Result<ContentCommand> {
    let (expected_bytes, expected_chunks) = expected_shape(input.manifest, input.range)?;
    let mut policy_refs = input.policy_refs;
    policy_refs.sort();
    policy_refs.dedup();
    debug_assert!(!profile.profile_ref.is_empty());
    debug_assert!(!input.manifest.manifest_ref.is_empty());
    Ok(ContentCommand {
        schema: CONTENT_COMMAND_SCHEMA.to_string(),
        operation_ref: input.operation_ref,
        adapter_ref: profile.profile_ref.clone(),
        operation: input.operation,
        manifest_ref: input.manifest.manifest_ref.clone(),
        range: input.range,
        expected_bytes,
        expected_chunks,
        submitted_tick: input.submitted_tick,
        deadline_tick: input.deadline_tick,
        retry_count: input.retry_count,
        cancelled: input.cancelled,
        policy_refs,
    })
}

pub fn assemble_verified(
    manifest: &ContentManifestDescriptor,
    state: &ContentPartialState,
    chunks: &[VerifiedChunkPayload],
) -> crate::failures::Result<Vec<u8>> {
    if !content_is_available(manifest, state) {
        return Err(crate::failures::Failure::invalid_harness(
            "content cannot be assembled before complete verification",
        ));
    }
    if chunks.len() != manifest.chunks.len() {
        return Err(crate::failures::Failure::invalid_harness("verified payload count does not match manifest"));
    }
    let manifest_chunk_size_bytes = usize::try_from(manifest.chunk_size_bytes)
        .map_err(|_| crate::failures::Failure::invalid_harness("manifest chunk size does not fit usize"))?;
    let mut bytes = Vec::new();
    for (position, (descriptor, payload)) in manifest.chunks.iter().zip(chunks).enumerate() {
        if payload.position != position || payload.chunk_ref != descriptor.chunk_ref {
            return Err(crate::failures::Failure::invalid_harness("verified payload ordering does not match manifest"));
        }
        let payload_length_bytes = u64::try_from(payload.bytes.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("verified payload length does not fit u64"))?;
        if payload_length_bytes != descriptor.length_bytes
            || crate::blocks::hash_chunk(&payload.bytes, manifest_chunk_size_bytes) != descriptor.chunk_ref
        {
            return Err(crate::failures::Failure::invalid_harness(
                "verified payload no longer matches canonical chunk identity",
            ));
        }
        bytes.extend_from_slice(&payload.bytes);
    }
    if u64::try_from(bytes.len()).ok() != Some(manifest.total_length_bytes) {
        return Err(crate::failures::Failure::invalid_harness("assembled content length does not match manifest"));
    }
    debug_assert_eq!(chunks.len(), manifest.chunks.len());
    debug_assert_eq!(u64::try_from(bytes.len()).ok(), Some(manifest.total_length_bytes));
    Ok(bytes)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum BackendProtection {
    Unprotected,
    Protected,
}

pub fn backend_protection_status(
    profile: &ContentAdapterProfile,
    manifest_ref: &str,
    protection: BackendProtection,
) -> crate::failures::Result<Artifact<ContentEvent>> {
    let is_protected = matches!(protection, BackendProtection::Protected);
    let terminal = ContentTerminal::Verified;
    let event = ContentEvent {
        schema: CONTENT_EVENT_SCHEMA.to_string(),
        operation_ref: crate::codec::content_ref_from_bytes(
            format!("protection\0{manifest_ref}\0{is_protected}").as_bytes(),
        ),
        manifest_ref: manifest_ref.to_string(),
        sequence: 0,
        terminal,
        chunk_ref: None,
        observed_bytes: 0,
        failure: None,
        evidence_refs: Vec::new(),
        non_claims: REQUIRED_CONTENT_NON_CLAIMS.to_vec(),
    };
    bind_event(profile, &event)
}

fn expected_shape(
    manifest: &ContentManifestDescriptor,
    range: Option<ContentRange>,
) -> crate::failures::Result<(u64, usize)> {
    match range {
        Some(range) => {
            let refs = required_chunks_for_range(manifest, range).map_err(|issue| {
                crate::failures::Failure::invalid_harness(format!("content range denied: {issue:?}"))
            })?;
            Ok((range.length_bytes, refs.len()))
        }
        None => Ok((manifest.total_length_bytes, manifest.chunks.len())),
    }
}

pub fn redb_index_status(
    profile: &ContentAdapterProfile,
    root: &crate::blocks::CapabilityChunkRoot,
    generation: u64,
) -> crate::failures::Result<Artifact<ContentAdapterStatus>> {
    let index = crate::blocks::index_status_with_root(root)?;
    bounded_status(StatusInput {
        profile,
        generation,
        active_operations: 0,
        queued_bytes: 0,
        terminal_counts: vec![
            (ContentTerminal::Verified, index.available_chunks),
            (ContentTerminal::Retryable, index.missing_chunks),
        ],
        backend_label: "redb-index-v1",
        issues: Vec::new(),
    })
}

pub struct StatusInput<'a> {
    pub profile: &'a ContentAdapterProfile,
    pub generation: u64,
    pub active_operations: u64,
    pub queued_bytes: u64,
    pub terminal_counts: Vec<(ContentTerminal, u64)>,
    pub backend_label: &'a str,
    pub issues: Vec<ContentIssue>,
}

pub fn bounded_status(input: StatusInput<'_>) -> crate::failures::Result<Artifact<ContentAdapterStatus>> {
    let StatusInput {
        profile,
        generation,
        active_operations,
        queued_bytes,
        mut terminal_counts,
        backend_label,
        issues,
    } = input;
    terminal_counts.sort_by_key(|(terminal, _count)| *terminal);
    let status = ContentAdapterStatus {
        schema: CONTENT_STATUS_SCHEMA.to_string(),
        profile_ref: profile.profile_ref.clone(),
        class: profile.class,
        generation,
        active_operations: crate::bounded::usize_from_u64(active_operations, "content active operations")?,
        queued_bytes,
        terminal_counts,
        backend_hint_ref: Some(backend_hint_ref(profile.class, backend_label)),
        issues,
        non_claims: REQUIRED_CONTENT_NON_CLAIMS.to_vec(),
    };
    debug_assert!(!profile.profile_ref.is_empty());
    debug_assert!(!status.non_claims.is_empty());
    crate::content_store_adapter::status(profile, &status)
}
