use super::*;

// Used only to fabricate test receipts; compiled with the synthetic fixture.
#[cfg(any(test, feature = "test-fixtures"))]
pub(super) const PASS_CHECKS: &[Check] = &[
    Check {
        name: "artifacts-dir-present",
        status: "pass",
    },
    Check {
        name: "profile-supported",
        status: "pass",
    },
    Check {
        name: "command-artifact-present",
        status: "pass",
    },
    Check {
        name: "status-artifact-present",
        status: "pass",
    },
    Check {
        name: "summary-artifact-present",
        status: "pass",
    },
    Check {
        name: "object-corpus-artifact-present",
        status: "pass",
    },
    Check {
        name: "status-json-parse",
        status: "pass",
    },
    Check {
        name: "status-metadata-complete",
        status: "pass",
    },
    Check {
        name: "status-tool-version-supported",
        status: "pass",
    },
    Check {
        name: "status-exit-consistent",
        status: "pass",
    },
    Check {
        name: "summary-lints-parse",
        status: "pass",
    },
    Check {
        name: "object-corpus-json-parse",
        status: "pass",
    },
    Check {
        name: "object-corpus-schema",
        status: "pass",
    },
    Check {
        name: "object-corpus-nonempty",
        status: "pass",
    },
    Check {
        name: "object-corpus-fingerprint",
        status: "pass",
    },
    Check {
        name: "object-corpus-critical-paths",
        status: "pass",
    },
    Check {
        name: SOURCE_SCOPE_OBJECT_CORPUS_CHECK,
        status: "pass",
    },
    Check {
        name: "command-shape",
        status: "pass",
    },
    Check {
        name: "status-config-current",
        status: "pass",
    },
    Check {
        name: "status-profile-current",
        status: "pass",
    },
    Check {
        name: "strict-status-clean",
        status: "pass",
    },
    Check {
        name: "no-critical-findings",
        status: "pass",
    },
    Check {
        name: "artifact-ref-binding",
        status: "pass",
    },
    Check {
        name: "structured-findings-bound",
        status: "pass",
    },
    Check {
        name: "structured-findings-keyed",
        status: "pass",
    },
    Check {
        name: "fingerprint-evidence-bound",
        status: "pass",
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GateFile {
    pub(super) artifact_ref: String,
    pub(super) text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct InputFiles {
    pub(super) command: Option<GateFile>,
    pub(super) status_file: Option<GateFile>,
    pub(super) summary: Option<GateFile>,
    pub(super) object_corpus: Option<GateFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DerivedEvidence {
    pub(super) structured_findings_ref: Option<String>,
    pub(super) structured_unkeyed: u64,
    pub(super) fingerprint_evidence_ref: Option<String>,
}

pub(super) struct EvidenceInput<'a> {
    pub(super) status: Option<&'a StatusArtifact>,
    pub(super) status_file: Option<&'a GateFile>,
    pub(super) summary: Option<&'a GateFile>,
    pub(super) object_corpus_receipt: Option<&'a ObjectCorpusReceipt>,
    pub(super) object_corpus: Option<&'a GateFile>,
    /// Source closure of the gated workspace over the object corpus paths.
    pub(super) source_closure_ref: Option<&'a str>,
}

pub(super) struct OutcomeFacts<'a> {
    pub(super) status: Option<&'a StatusArtifact>,
    pub(super) counts: &'a FindingCounts,
    pub(super) has_artifact_bindings: bool,
    pub(super) has_structured_findings_ref: bool,
    pub(super) structured_unkeyed: u64,
    pub(super) has_fingerprint_evidence_ref: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct FindingCounts {
    pub(super) total: u64,
    pub(super) warnings: u64,
    pub(super) errors: u64,
    pub(super) autofixable: u64,
    pub(super) critical: u64,
    pub(super) uncovered: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FindingEntry {
    pub(super) key: String,
    pub(super) lint: String,
    pub(super) crate_name: String,
    pub(super) location: String,
    pub(super) count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CurrentOctetRun {
    pub(super) status_ref: String,
    pub(super) summary_ref: String,
    pub(super) object_corpus_ref: String,
    pub(super) status: StatusArtifact,
    pub(super) findings: OrderedMap<String, FindingEntry>,
    pub(super) unkeyed_findings: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParsedWarningBaseline {
    pub(super) baseline_ref: String,
    pub(super) expires_at: String,
    pub(super) config_hash: String,
    pub(super) profile_hash: String,
    pub(super) findings: OrderedMap<String, FindingEntry>,
    pub(super) allowed_profiles: Vec<String>,
    pub(super) target_next: u64,
    pub(super) review_refs: Vec<String>,
}

pub(super) struct BaselineFacts {
    pub(super) has_bound_review_refs: bool,
    pub(super) is_profile_allowed: bool,
    pub(super) is_baseline_current: bool,
    pub(super) is_config_current: bool,
    pub(super) is_profile_hash_current: bool,
    pub(super) is_within_shrink_target: bool,
    pub(super) has_zero_unkeyed_findings: bool,
}

pub(super) struct DiagnosticInput<'a> {
    pub(super) input: &'a OctetBaselineCheckInput,
    pub(super) baseline: &'a ParsedWarningBaseline,
    pub(super) run: &'a CurrentOctetRun,
    pub(super) facts: &'a BaselineFacts,
    pub(super) new_findings: &'a [FindingEntry],
    pub(super) critical_unreviewed: &'a [FindingEntry],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParsedReviewManifest {
    pub(super) review_ref: String,
    pub(super) profile: String,
    pub(super) expires_at: String,
    pub(super) finding_keys: Vec<String>,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(super) struct StatusArtifact {
    pub(super) status: String,
    pub(super) exit_code: i64,
    pub(super) metadata: Metadata,
    pub(super) total_findings: u64,
    pub(super) warning_findings: u64,
    pub(super) error_findings: u64,
    pub(super) autofixable_findings: u64,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(super) struct ObjectCorpusReceipt {
    pub(super) schema: Option<String>,
    pub(super) schema_version: Option<u64>,
    pub(super) object_count: Option<u64>,
    pub(super) source_paths: Option<Vec<String>>,
    pub(super) object_set_hash: Option<String>,
    pub(super) pure_cache_blocked_count: Option<u64>,
    pub(super) replay: Option<ObjectCorpusReplay>,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(super) struct ObjectCorpusReplay {
    pub(super) command: Option<String>,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(super) struct Metadata {
    pub(super) tool_name: String,
    pub(super) tool_version: String,
    pub(super) rustc_version: String,
    pub(super) toolchain: String,
    pub(super) profile_hash: String,
    pub(super) config_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct WorkspaceOctetConfig {
    pub(super) default_scope: Vec<String>,
    pub(super) cargo_check_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EffectiveOctetCommand {
    pub(super) scope_args: Vec<String>,
    pub(super) cargo_check_args: Vec<String>,
    pub(super) output_format: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ExpectedMetadata {
    pub(super) config_hash: String,
    pub(super) profile_hash: String,
}
