#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod capsule;
mod closure;
mod request;
mod trace;

pub use capsule::*;
pub use closure::*;
pub use request::*;
pub use trace::*;

use super::*;

const BLAKE3_PREFIX: &str = "blake3:";
const BLAKE3_HEX_LENGTH: usize = 64;

pub(crate) fn validate_playback_bounds(bounds: &PlaybackBounds) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_REPLAY_DIAGNOSTICS);
    if bounds.max_steps == 0 || bounds.max_steps > MAX_WORLD_REPLAY_STEPS {
        issues.push(PlaybackIssue::InvalidBounds("max-steps"));
    }
    if bounds.max_members == 0 || bounds.max_members > MAX_WORLD_REPLAY_MEMBERS {
        issues.push(PlaybackIssue::InvalidBounds("max-members"));
    }
    if bounds.max_member_bytes == 0 || bounds.max_member_bytes > MAX_WORLD_REPLAY_MEMBER_BYTES {
        issues.push(PlaybackIssue::InvalidBounds("max-member-bytes"));
    }
    if bounds.max_total_bytes < bounds.max_member_bytes || bounds.max_total_bytes > MAX_WORLD_REPLAY_TOTAL_BYTES {
        issues.push(PlaybackIssue::InvalidBounds("max-total-bytes"));
    }
    if bounds.max_field_path_segments == 0 || bounds.max_field_path_segments > MAX_WORLD_REPLAY_FIELD_PATH_SEGMENTS {
        issues.push(PlaybackIssue::InvalidBounds("max-field-path-segments"));
    }
    if bounds.max_field_segment_bytes == 0 || bounds.max_field_segment_bytes > MAX_WORLD_REPLAY_FIELD_SEGMENT_BYTES {
        issues.push(PlaybackIssue::InvalidBounds("max-field-segment-bytes"));
    }
    if bounds.max_diagnostics == 0 || bounds.max_diagnostics > MAX_WORLD_REPLAY_DIAGNOSTICS {
        issues.push(PlaybackIssue::InvalidBounds("max-diagnostics"));
    }
    debug_assert!(!issues.is_empty() || bounds.max_steps > 0);
    debug_assert!(!issues.is_empty() || bounds.max_total_bytes >= bounds.max_member_bytes);
    issues
}

pub(crate) fn validate_playback_profile(profile: &PlaybackProfile) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_REPLAY_DIAGNOSTICS);
    match profile.kind {
        PlaybackProfileKind::Logical => {
            if profile.cohort_ref.is_some() {
                issues.push(PlaybackIssue::LogicalCohortUnexpected);
            }
            if profile.snapshot_descriptor_ref.is_some() {
                issues.push(PlaybackIssue::LogicalSnapshotDescriptorUnexpected);
            }
        }
        PlaybackProfileKind::Opaque => {
            if profile.cohort_ref.is_none() {
                issues.push(PlaybackIssue::OpaqueCohortMissing);
            }
            if profile.snapshot_descriptor_ref.is_none() {
                issues.push(PlaybackIssue::OpaqueSnapshotDescriptorMissing);
            }
        }
    }
    if profile.snapshot_descriptor_ref.as_ref().is_some_and(|reference| !valid_reference(reference)) {
        issues.push(PlaybackIssue::InvalidReference("snapshot-descriptor-ref"));
    }
    debug_assert!(!issues.is_empty() || profile.kind != PlaybackProfileKind::Logical || profile.cohort_ref.is_none());
    debug_assert!(!issues.is_empty() || profile.kind != PlaybackProfileKind::Opaque || profile.cohort_ref.is_some());
    issues
}

pub(crate) fn valid_reference(value: &str) -> bool {
    value.strip_prefix(BLAKE3_PREFIX).is_some_and(|hex| {
        hex.len() == BLAKE3_HEX_LENGTH && hex.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    })
}

pub(crate) fn valid_field_segment(value: &str, maximum: usize) -> bool {
    !value.is_empty()
        && value.len() <= maximum
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/' | b'[' | b']'))
}

pub(crate) fn sorted_issues(mut issues: Vec<PlaybackIssue>) -> Vec<PlaybackIssue> {
    issues.sort();
    issues.dedup();
    issues
}

pub(crate) fn bounded_sorted_issues(issues: Vec<PlaybackIssue>, maximum: usize) -> Vec<PlaybackIssue> {
    let mut issues = sorted_issues(issues);
    if issues.len() > maximum {
        let retained = maximum.saturating_sub(1);
        issues.truncate(retained);
        issues.push(PlaybackIssue::DiagnosticLimitExceeded);
        issues.sort();
    }
    issues
}
