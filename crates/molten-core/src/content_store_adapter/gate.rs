use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The load already admitted when a command is preflighted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContentBacklog {
    pub active_operations: u64,
    pub queued_bytes: u64,
}

// r[impl molten.content_store_adapter.port_contract]
// r[impl molten.content_store_adapter.streaming_bounds]
pub fn preflight_content_operation(
    profile: &ContentAdapterProfile,
    manifest: &ContentManifestDescriptor,
    command: &ContentCommand,
    backlog: ContentBacklog,
) -> ContentPreflight {
    let mut issues = validate_content_profile(profile);
    issues.extend(validate_manifest_descriptor(manifest));
    validate_command_shape(command, &mut issues);
    validate_binding(profile, manifest, command, &mut issues);
    validate_resources(profile, manifest, command, backlog, &mut issues);
    let required_chunk_refs = required_chunks(manifest, command, &mut issues);
    let terminal = if command.cancelled || command.operation == ContentOperation::Cancel {
        issues.push(ContentIssue::Cancelled);
        ContentTerminal::Cancelled
    } else if issues.is_empty() {
        ContentTerminal::Accepted
    } else {
        ContentTerminal::Denied
    };
    debug_assert!(terminal != ContentTerminal::Accepted || issues.is_empty());
    debug_assert!(terminal != ContentTerminal::Cancelled || issues.contains(&ContentIssue::Cancelled));
    ContentPreflight {
        terminal,
        required_chunk_refs,
        issues,
    }
}

fn validate_command_shape(command: &ContentCommand, issues: &mut impl crate::accumulate::VecSink<ContentIssue>) {
    if command.schema != CONTENT_COMMAND_SCHEMA {
        issues.push_item(ContentIssue::SchemaMismatch("content-command"));
    }
    for (field, reference) in [
        ("content-operation-ref", command.operation_ref.as_str()),
        ("content-adapter-ref", command.adapter_ref.as_str()),
        ("content-command-manifest-ref", command.manifest_ref.as_str()),
    ] {
        validate_ref(crate::shared::FieldTag(field), reference, issues);
    }
    validate_ref_list("content-command-policy-ref", &command.policy_refs, issues);
    validate_command_bounds(command, issues);
}

fn validate_command_bounds(command: &ContentCommand, issues: &mut impl crate::accumulate::VecSink<ContentIssue>) {
    if command.expected_bytes == 0 {
        issues.push_item(ContentIssue::ZeroBound("content-command-expected-bytes"));
    }
    if command.expected_chunks == 0 {
        issues.push_item(ContentIssue::ZeroBound("content-command-expected-chunks"));
    }
    if command.deadline_tick < command.submitted_tick {
        issues.push_item(ContentIssue::DeadlineExceeded);
    }
    if (command.operation == ContentOperation::RangeRead) != command.range.is_some() {
        issues.push_item(ContentIssue::RangeExceeded);
    }
}

pub fn required_chunks_for_range(
    manifest: &ContentManifestDescriptor,
    range: ContentRange,
) -> Result<Vec<String>, ContentIssue> {
    if range.length_bytes == 0 {
        return Err(ContentIssue::RangeExceeded);
    }
    let end = range.offset_bytes.checked_add(range.length_bytes).ok_or(ContentIssue::ArithmeticOverflow)?;
    if end > manifest.total_length_bytes {
        return Err(ContentIssue::RangeExceeded);
    }
    let mut offset_bytes = 0_u64;
    let mut required = Vec::with_capacity(manifest.chunks.len());
    for chunk in &manifest.chunks {
        let chunk_end = offset_bytes.checked_add(chunk.length_bytes).ok_or(ContentIssue::ArithmeticOverflow)?;
        if ranges_overlap(
            ByteSpan {
                start: range.offset_bytes,
                end,
            },
            ByteSpan {
                start: offset_bytes,
                end: chunk_end,
            },
        ) {
            required.push(chunk.chunk_ref.clone());
        }
        offset_bytes = chunk_end;
    }
    debug_assert!(end <= manifest.total_length_bytes);
    debug_assert!(required.len() <= manifest.chunks.len());
    Ok(required)
}

fn validate_binding(
    profile: &ContentAdapterProfile,
    manifest: &ContentManifestDescriptor,
    command: &ContentCommand,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    if command.adapter_ref != profile.profile_ref {
        issues.push_item(ContentIssue::AdapterMismatch);
    }
    if command.manifest_ref != manifest.manifest_ref {
        issues.push_item(ContentIssue::ManifestMismatch);
    }
    if let Some(capability) = command.operation.required_capability()
        && !profile.capabilities.contains(&capability)
    {
        issues.push_item(ContentIssue::UnsupportedCapability);
    }
    for chunk in &manifest.chunks {
        if !profile.supported_transforms.contains(&chunk.transform) {
            issues.push_item(ContentIssue::UnsupportedTransform(chunk.transform.clone()));
        }
    }
}

fn validate_resources(
    profile: &ContentAdapterProfile,
    manifest: &ContentManifestDescriptor,
    command: &ContentCommand,
    backlog: ContentBacklog,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    validate_manifest_resources(profile, manifest, command, issues);
    validate_backlog_resources(profile, command, backlog, issues);
}

fn validate_manifest_resources(
    profile: &ContentAdapterProfile,
    manifest: &ContentManifestDescriptor,
    command: &ContentCommand,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    if manifest.total_length_bytes > profile.bounds.max_total_bytes
        || command.expected_bytes > profile.bounds.max_total_bytes
    {
        issues.push_item(ContentIssue::TotalBytesExceeded);
    }
    if manifest.chunks.len() > profile.bounds.max_chunk_count
        || command.expected_chunks > profile.bounds.max_chunk_count
    {
        issues.push_item(ContentIssue::ChunkCountExceeded);
    }
    if manifest.chunks.iter().any(|chunk| chunk.length_bytes > profile.bounds.max_chunk_bytes) {
        issues.push_item(ContentIssue::ChunkBytesExceeded);
    }
    if command.expected_bytes > profile.bounds.max_memory_bytes {
        issues.push_item(ContentIssue::MemoryExceeded);
    }
}

fn validate_backlog_resources(
    profile: &ContentAdapterProfile,
    command: &ContentCommand,
    backlog: ContentBacklog,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    validate_backlog_limits(profile, command, backlog, issues);
    validate_command_limits(profile, command, issues);
}

fn validate_backlog_limits(
    profile: &ContentAdapterProfile,
    command: &ContentCommand,
    backlog: ContentBacklog,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    if usize::try_from(backlog.active_operations)
        .map_or(true, |active| active >= profile.bounds.max_concurrent_operations)
    {
        issues.push_item(ContentIssue::ConcurrencyExceeded);
    }
    match backlog.queued_bytes.checked_add(command.expected_bytes) {
        Some(total) if total > profile.bounds.max_queued_bytes => issues.push_item(ContentIssue::QueueExceeded),
        Some(_) => {}
        None => issues.push_item(ContentIssue::ArithmeticOverflow),
    }
}

fn validate_command_limits(
    profile: &ContentAdapterProfile,
    command: &ContentCommand,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    match command.submitted_tick.checked_add(profile.bounds.max_deadline_ticks) {
        Some(maximum) if command.deadline_tick > maximum => issues.push_item(ContentIssue::DeadlineExceeded),
        Some(_) => {}
        None => issues.push_item(ContentIssue::ArithmeticOverflow),
    }
    if command.retry_count > profile.bounds.max_retries {
        issues.push_item(ContentIssue::RetryExceeded);
    }
    if let Some(range) = command.range
        && range.length_bytes > profile.bounds.max_range_bytes
    {
        issues.push_item(ContentIssue::RangeExceeded);
    }
}

fn required_chunks(
    manifest: &ContentManifestDescriptor,
    command: &ContentCommand,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) -> Vec<String> {
    match command.range {
        Some(range) => match required_chunks_for_range(manifest, range) {
            Ok(required) => required,
            Err(issue) => {
                issues.push_item(issue);
                Vec::new()
            }
        },
        None => manifest.chunks.iter().map(|chunk| chunk.chunk_ref.clone()).collect(),
    }
}

#[derive(Clone, Copy)]
struct ByteSpan {
    start: u64,
    end: u64,
}

const fn ranges_overlap(left: ByteSpan, right: ByteSpan) -> bool {
    left.start < right.end && right.start < left.end
}
