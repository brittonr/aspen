//! Pure receipt-first cluster run-directory assessment.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub const RUN_DIRECTORY_PASS: &str = "pass";
pub const RUN_DIRECTORY_DENY: &str = "deny";
pub const ARTIFACT_FORMAT_PRESERVES: &str = "preserves";
pub const ARTIFACT_FORMAT_TEXT: &str = "text";
pub const BLAKE3_CONTENT_REF_PREFIX: &str = "blake3:";
const BLAKE3_HEX_LENGTH: usize = 64;
const BLAKE3_CONTENT_REF_LENGTH: usize = BLAKE3_CONTENT_REF_PREFIX.len().saturating_add(BLAKE3_HEX_LENGTH);
pub const MAX_RUN_ARTIFACTS: usize = 4_096;
const _: () = assert!(MAX_RUN_ARTIFACTS > 0);

pub const REQUIRED_CLUSTER_RUN_ARTIFACT_KINDS: &[&str] = &[
    "cluster-harness-fixture-metadata",
    "cluster-harness-command-plan",
    "local-multiprocess-plan",
    "local-multiprocess-executable-run",
    "cluster-lifecycle-run",
    "cluster-harness-drift-summary",
    "cluster-harness-cleanup",
    "cluster-harness-run",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunArtifactIndexEntry {
    pub relative_path: String,
    pub artifact_kind: String,
    pub expected_ref: String,
    pub format: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunArtifactObservation {
    pub relative_path: String,
    pub artifact_kind: String,
    pub observed_ref: Option<String>,
    pub format: String,
    pub canonical: bool,
    pub pass_eligible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstDivergence {
    pub relative_path: String,
    pub artifact_kind: String,
    pub expected: String,
    pub observed: String,
    pub reason: String,
    pub diagnostic_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunDirectoryAssessment {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub first_divergence: Option<FirstDivergence>,
}

// r[impl molten.testing.receipt_first_cluster_harness.run_artifact_directory]
// r[impl molten.testing.receipt_first_cluster_harness.failure_triage]
pub fn assess_run_directory(
    entries: &[RunArtifactIndexEntry],
    observations: &[RunArtifactObservation],
) -> RunDirectoryAssessment {
    let mut triage = Triage {
        diagnostics: Vec::new(),
        first_divergence: None,
    };
    if entries.is_empty() {
        triage.push("cluster-run-index-empty");
    }
    if entries.len() > MAX_RUN_ARTIFACTS {
        triage.push(format!("cluster-run-index-too-large:{}", entries.len()));
    }
    let observation_by_path = collect_observations(observations, &mut triage);
    let mut indexed_paths = alloc::collections::BTreeSet::new();
    let mut indexed_kinds = alloc::collections::BTreeSet::new();
    let mut previous_path: Option<&str> = None;

    for entry in entries.iter().take(MAX_RUN_ARTIFACTS) {
        validate_index_entry(entry, previous_path, &mut triage);
        previous_path = Some(&entry.relative_path);
        if !indexed_paths.insert(entry.relative_path.as_str()) {
            record_divergence(&mut triage, entry, &entry.expected_ref, "duplicate-index-path");
        }
        indexed_kinds.insert(entry.artifact_kind.as_str());
        assess_indexed_artifact(entry, observation_by_path.get(entry.relative_path.as_str()).copied(), &mut triage);
    }
    require_indexed_kinds(&indexed_kinds, &mut triage);
    reject_unindexed_observations(observations, &indexed_paths, &mut triage);

    let Triage {
        mut diagnostics,
        first_divergence,
    } = triage;
    diagnostics.sort();
    diagnostics.dedup();
    RunDirectoryAssessment {
        decision: if diagnostics.is_empty() {
            RUN_DIRECTORY_PASS.to_string()
        } else {
            RUN_DIRECTORY_DENY.to_string()
        },
        diagnostics,
        first_divergence,
    }
}

/// Bounded diagnostics plus the first divergence, accumulated in assessment order.
struct Triage {
    diagnostics: Vec<String>,
    first_divergence: Option<FirstDivergence>,
}

impl Triage {
    fn push(&mut self, diagnostic: impl Into<String>) {
        if self.diagnostics.len() < MAX_RUN_ARTIFACTS {
            self.diagnostics.push(diagnostic.into());
        }
    }

    /// Records `diagnostic`; only the first divergence is kept, built from its diagnostic.
    fn diverge(&mut self, diagnostic: String, divergence: impl FnOnce(String) -> FirstDivergence) {
        self.push(&diagnostic);
        if self.first_divergence.is_none() {
            self.first_divergence = Some(divergence(diagnostic));
        }
    }
}

fn require_indexed_kinds(indexed_kinds: &alloc::collections::BTreeSet<&str>, triage: &mut Triage) {
    for required_kind in REQUIRED_CLUSTER_RUN_ARTIFACT_KINDS {
        if !indexed_kinds.contains(required_kind) {
            record_missing_kind(triage, required_kind);
        }
    }
}

fn record_missing_kind(triage: &mut Triage, required_kind: &str) {
    triage.diverge(format!("cluster-run-missing-required-kind:{required_kind}"), |reason| FirstDivergence {
        relative_path: "<index>".to_string(),
        artifact_kind: required_kind.to_string(),
        expected: "present".to_string(),
        observed: "missing".to_string(),
        reason,
        diagnostic_only: true,
    });
}

fn reject_unindexed_observations(
    observations: &[RunArtifactObservation],
    indexed_paths: &alloc::collections::BTreeSet<&str>,
    triage: &mut Triage,
) {
    for observation in observations {
        if !indexed_paths.contains(observation.relative_path.as_str()) {
            record_unexpected_observation(triage, observation);
        }
    }
}

fn record_unexpected_observation(triage: &mut Triage, observation: &RunArtifactObservation) {
    triage.diverge(format!("cluster-run-unexpected-artifact:{}", observation.relative_path), |reason| {
        FirstDivergence {
            relative_path: observation.relative_path.clone(),
            artifact_kind: observation.artifact_kind.clone(),
            expected: "absent".to_string(),
            observed: observation.observed_ref.clone().unwrap_or_else(|| "unreadable".to_string()),
            reason,
            diagnostic_only: true,
        }
    });
}

fn collect_observations<'a>(
    observations: &'a [RunArtifactObservation],
    triage: &mut Triage,
) -> alloc::collections::BTreeMap<&'a str, &'a RunArtifactObservation> {
    let mut by_path = alloc::collections::BTreeMap::new();
    for observation in observations.iter().take(MAX_RUN_ARTIFACTS) {
        if by_path.insert(observation.relative_path.as_str(), observation).is_some() {
            record_duplicate_observation(triage, observation);
        }
    }
    if observations.len() > MAX_RUN_ARTIFACTS {
        triage.push(format!("cluster-run-observation-set-too-large:{}", observations.len()));
    }
    by_path
}

fn record_duplicate_observation(triage: &mut Triage, observation: &RunArtifactObservation) {
    triage.diverge(format!("cluster-run-duplicate-observation:{}", observation.relative_path), |reason| {
        FirstDivergence {
            relative_path: observation.relative_path.clone(),
            artifact_kind: observation.artifact_kind.clone(),
            expected: "one-observation".to_string(),
            observed: "duplicate-observation".to_string(),
            reason,
            diagnostic_only: true,
        }
    });
}

fn validate_index_entry(entry: &RunArtifactIndexEntry, previous_path: Option<&str>, triage: &mut Triage) {
    let is_invalid_path = !safe_relative_path(&entry.relative_path);
    if is_invalid_path {
        record_divergence(triage, entry, &entry.relative_path, "unsafe-relative-path");
    }
    if previous_path.is_some_and(|previous| previous >= entry.relative_path.as_str()) {
        record_divergence(triage, entry, &entry.relative_path, "index-not-sorted");
    }
    if entry.artifact_kind.trim().is_empty() || entry.artifact_kind.trim() != entry.artifact_kind {
        record_divergence(triage, entry, &entry.artifact_kind, "invalid-artifact-kind");
    }
    if !valid_content_ref(&entry.expected_ref) {
        record_divergence(triage, entry, &entry.expected_ref, "invalid-expected-ref");
    }
    if !matches!(entry.format.as_str(), ARTIFACT_FORMAT_PRESERVES | ARTIFACT_FORMAT_TEXT) {
        record_divergence(triage, entry, &entry.format, "unsupported-artifact-format");
    }
}

fn assess_indexed_artifact(
    entry: &RunArtifactIndexEntry,
    observation: Option<&RunArtifactObservation>,
    triage: &mut Triage,
) {
    let Some(observation) = observation else {
        record_divergence(triage, entry, "missing", "missing-artifact");
        return;
    };
    if observation.artifact_kind != entry.artifact_kind {
        record_divergence(triage, entry, &observation.artifact_kind, "artifact-kind-mismatch");
    }
    if observation.format != entry.format {
        record_divergence(triage, entry, &observation.format, "artifact-format-mismatch");
    }
    if !observation.canonical {
        record_divergence(triage, entry, "non-canonical", "non-canonical-artifact");
    }
    match observation.observed_ref.as_deref() {
        Some(observed_ref) if observed_ref == entry.expected_ref => {}
        Some(observed_ref) => record_divergence(triage, entry, observed_ref, "content-ref-mismatch"),
        None => record_divergence(triage, entry, "unreadable", "unreadable-artifact"),
    }
    if !observation.pass_eligible {
        record_divergence(triage, entry, "deny", "artifact-not-pass-eligible");
    }
}

fn record_divergence(triage: &mut Triage, entry: &RunArtifactIndexEntry, observed: &str, reason: &str) {
    triage.diverge(format!("cluster-run-{reason}:{}", entry.relative_path), |diagnostic| FirstDivergence {
        relative_path: entry.relative_path.clone(),
        artifact_kind: entry.artifact_kind.clone(),
        expected: entry.expected_ref.clone(),
        observed: observed.to_string(),
        reason: diagnostic,
        diagnostic_only: true,
    });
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

#[cfg(test)]
mod tests;
