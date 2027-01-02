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
        checks::validate_index_entry(entry, previous_path, &mut triage);
        previous_path = Some(&entry.relative_path);
        if !indexed_paths.insert(entry.relative_path.as_str()) {
            checks::record_divergence(&mut triage, entry, checks::Divergence::DuplicateIndexPath(&entry.expected_ref));
        }
        indexed_kinds.insert(entry.artifact_kind.as_str());
        checks::assess_indexed_artifact(
            entry,
            observation_by_path.get(entry.relative_path.as_str()).copied(),
            &mut triage,
        );
    }
    require_indexed_kinds(&indexed_kinds, &mut triage);
    reject_unindexed_observations(observations, &indexed_paths, &mut triage);

    let Triage {
        mut diagnostics,
        first_divergence,
    } = triage;
    diagnostics.sort();
    diagnostics.dedup();
    debug_assert!(diagnostics.len() <= MAX_RUN_ARTIFACTS);
    debug_assert!(first_divergence.is_none() || !diagnostics.is_empty());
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

mod checks;

#[cfg(test)]
mod tests;
