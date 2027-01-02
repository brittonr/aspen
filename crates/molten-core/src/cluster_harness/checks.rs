use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[octet::sealed_enum]
pub(super) enum Divergence<'a> {
    DuplicateIndexPath(&'a str),
    UnsafePath(&'a str),
    NotSorted(&'a str),
    InvalidKind(&'a str),
    InvalidExpectedRef(&'a str),
    UnsupportedFormat(&'a str),
    Missing,
    KindMismatch(&'a str),
    FormatMismatch(&'a str),
    NonCanonical,
    RefMismatch(&'a str),
    Unreadable,
    NotPassEligible,
}

pub(super) fn validate_index_entry(entry: &RunArtifactIndexEntry, previous_path: Option<&str>, triage: &mut Triage) {
    if !safe_relative_path(&entry.relative_path) {
        record_divergence(triage, entry, Divergence::UnsafePath(&entry.relative_path));
    }
    if previous_path.is_some_and(|previous| previous >= entry.relative_path.as_str()) {
        record_divergence(triage, entry, Divergence::NotSorted(&entry.relative_path));
    }
    if entry.artifact_kind.trim().is_empty() || entry.artifact_kind.trim() != entry.artifact_kind {
        record_divergence(triage, entry, Divergence::InvalidKind(&entry.artifact_kind));
    }
    if !valid_content_ref(&entry.expected_ref) {
        record_divergence(triage, entry, Divergence::InvalidExpectedRef(&entry.expected_ref));
    }
    if !matches!(entry.format.as_str(), ARTIFACT_FORMAT_PRESERVES | ARTIFACT_FORMAT_TEXT) {
        record_divergence(triage, entry, Divergence::UnsupportedFormat(&entry.format));
    }
}

pub(super) fn assess_indexed_artifact(
    entry: &RunArtifactIndexEntry,
    observation: Option<&RunArtifactObservation>,
    triage: &mut Triage,
) {
    let Some(observation) = observation else {
        record_divergence(triage, entry, Divergence::Missing);
        return;
    };
    if observation.artifact_kind != entry.artifact_kind {
        record_divergence(triage, entry, Divergence::KindMismatch(&observation.artifact_kind));
    }
    if observation.format != entry.format {
        record_divergence(triage, entry, Divergence::FormatMismatch(&observation.format));
    }
    if !observation.canonical {
        record_divergence(triage, entry, Divergence::NonCanonical);
    }
    match observation.observed_ref.as_deref() {
        Some(observed_ref) if observed_ref == entry.expected_ref => {}
        Some(observed_ref) => record_divergence(triage, entry, Divergence::RefMismatch(observed_ref)),
        None => record_divergence(triage, entry, Divergence::Unreadable),
    }
    if !observation.pass_eligible {
        record_divergence(triage, entry, Divergence::NotPassEligible);
    }
    debug_assert!(observation.artifact_kind == entry.artifact_kind || !triage.diagnostics.is_empty());
    debug_assert!(observation.pass_eligible || !triage.diagnostics.is_empty());
}

pub(super) fn record_divergence(triage: &mut Triage, entry: &RunArtifactIndexEntry, kind: Divergence<'_>) {
    let (observed, reason) = match kind {
        Divergence::DuplicateIndexPath(val) => (val, "duplicate-index-path"),
        Divergence::UnsafePath(val) => (val, "unsafe-relative-path"),
        Divergence::NotSorted(val) => (val, "index-not-sorted"),
        Divergence::InvalidKind(val) => (val, "invalid-artifact-kind"),
        Divergence::InvalidExpectedRef(val) => (val, "invalid-expected-ref"),
        Divergence::UnsupportedFormat(val) => (val, "unsupported-artifact-format"),
        Divergence::Missing => ("missing", "missing-artifact"),
        Divergence::KindMismatch(val) => (val, "artifact-kind-mismatch"),
        Divergence::FormatMismatch(val) => (val, "artifact-format-mismatch"),
        Divergence::NonCanonical => ("non-canonical", "non-canonical-artifact"),
        Divergence::RefMismatch(val) => (val, "content-ref-mismatch"),
        Divergence::Unreadable => ("unreadable", "unreadable-artifact"),
        Divergence::NotPassEligible => ("deny", "artifact-not-pass-eligible"),
    };
    debug_assert!(!reason.is_empty());
    triage.diverge(format!("cluster-run-{reason}:{}", entry.relative_path), |diagnostic| FirstDivergence {
        relative_path: entry.relative_path.clone(),
        artifact_kind: entry.artifact_kind.clone(),
        expected: entry.expected_ref.clone(),
        observed: observed.to_string(),
        reason: diagnostic,
        diagnostic_only: true,
    });
    debug_assert!(triage.first_divergence.is_some());
}

fn safe_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.ends_with('/')
        && !path.contains('\t')
        && !path.contains('\n')
        && path.split('/').all(|component| !component.is_empty() && component != "." && component != "..")
}

fn valid_content_ref(reference: &str) -> bool {
    reference.len() == BLAKE3_CONTENT_REF_LENGTH
        && reference.starts_with(BLAKE3_CONTENT_REF_PREFIX)
        && reference[BLAKE3_CONTENT_REF_PREFIX.len()..]
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}
