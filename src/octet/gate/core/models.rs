use super::super::*;

// Used only to fabricate test receipts; compiled with the synthetic fixture.
#[cfg(any(test, feature = "test-fixtures"))]
pub(in super::super) const PASS_CHECKS: &[Check] = &[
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
pub(in super::super) struct GateFile {
    pub(in super::super) artifact_ref: String,
    pub(in super::super) text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct InputFiles {
    pub(in super::super) command: Option<GateFile>,
    pub(in super::super) status_file: Option<GateFile>,
    pub(in super::super) summary: Option<GateFile>,
    pub(in super::super) object_corpus: Option<GateFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct DerivedEvidence {
    pub(in super::super) structured_findings_ref: Option<String>,
    pub(in super::super) structured_unkeyed: u64,
    pub(in super::super) fingerprint_evidence_ref: Option<String>,
}

pub(in super::super) struct EvidenceInput<'a> {
    pub(in super::super) status: Option<&'a StatusArtifact>,
    pub(in super::super) status_file: Option<&'a GateFile>,
    pub(in super::super) summary: Option<&'a GateFile>,
    pub(in super::super) object_corpus_receipt: Option<&'a ObjectCorpusReceipt>,
    pub(in super::super) object_corpus: Option<&'a GateFile>,
    /// Source closure of the gated workspace over the object corpus paths.
    pub(in super::super) source_closure_ref: Option<&'a str>,
}

pub(in super::super) struct OutcomeFacts<'a> {
    pub(in super::super) status: Option<&'a StatusArtifact>,
    pub(in super::super) counts: &'a FindingCounts,
    pub(in super::super) has_artifact_bindings: bool,
    pub(in super::super) has_structured_findings_ref: bool,
    pub(in super::super) structured_unkeyed: u64,
    pub(in super::super) has_fingerprint_evidence_ref: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in super::super) struct FindingCounts {
    pub(in super::super) total: u64,
    pub(in super::super) warnings: u64,
    pub(in super::super) errors: u64,
    pub(in super::super) autofixable: u64,
    pub(in super::super) critical: u64,
    pub(in super::super) uncovered: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct FindingEntry {
    pub(in super::super) key: String,
    pub(in super::super) lint: String,
    pub(in super::super) crate_name: String,
    pub(in super::super) location: String,
    pub(in super::super) count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct CurrentOctetRun {
    pub(in super::super) status_ref: String,
    pub(in super::super) summary_ref: String,
    pub(in super::super) object_corpus_ref: String,
    pub(in super::super) status: StatusArtifact,
    pub(in super::super) findings: OrderedMap<String, FindingEntry>,
    pub(in super::super) unkeyed_findings: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ParsedWarningBaseline {
    pub(in super::super) baseline_ref: String,
    pub(in super::super) expires_at: String,
    pub(in super::super) config_hash: String,
    pub(in super::super) profile_hash: String,
    pub(in super::super) findings: OrderedMap<String, FindingEntry>,
    pub(in super::super) allowed_profiles: Vec<String>,
    pub(in super::super) target_next: u64,
    pub(in super::super) review_refs: Vec<String>,
}

pub(in super::super) struct BaselineFacts {
    pub(in super::super) has_bound_review_refs: bool,
    pub(in super::super) is_profile_allowed: bool,
    pub(in super::super) is_baseline_current: bool,
    pub(in super::super) is_config_current: bool,
    pub(in super::super) is_profile_hash_current: bool,
    pub(in super::super) is_within_shrink_target: bool,
    pub(in super::super) has_zero_unkeyed_findings: bool,
}

pub(in super::super) struct DiagnosticInput<'a> {
    pub(in super::super) input: &'a OctetBaselineCheckInput,
    pub(in super::super) baseline: &'a ParsedWarningBaseline,
    pub(in super::super) run: &'a CurrentOctetRun,
    pub(in super::super) facts: &'a BaselineFacts,
    pub(in super::super) new_findings: &'a [FindingEntry],
    pub(in super::super) critical_unreviewed: &'a [FindingEntry],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ParsedReviewManifest {
    pub(in super::super) review_ref: String,
    pub(in super::super) profile: String,
    pub(in super::super) expires_at: String,
    pub(in super::super) finding_keys: Vec<String>,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(in super::super) struct StatusArtifact {
    pub(in super::super) status: String,
    pub(in super::super) exit_code: i64,
    pub(in super::super) metadata: Metadata,
    pub(in super::super) total_findings: u64,
    pub(in super::super) warning_findings: u64,
    pub(in super::super) error_findings: u64,
    pub(in super::super) autofixable_findings: u64,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(in super::super) struct ObjectCorpusReceipt {
    pub(in super::super) schema: Option<String>,
    pub(in super::super) schema_version: Option<u64>,
    pub(in super::super) object_count: Option<u64>,
    pub(in super::super) source_paths: Option<Vec<String>>,
    pub(in super::super) object_set_hash: Option<String>,
    pub(in super::super) pure_cache_blocked_count: Option<u64>,
    pub(in super::super) replay: Option<ObjectCorpusReplay>,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(in super::super) struct ObjectCorpusReplay {
    pub(in super::super) command: Option<String>,
}

#[derive(Debug, serde::Deserialize, Clone, PartialEq, Eq)]
pub(in super::super) struct Metadata {
    pub(in super::super) tool_name: String,
    pub(in super::super) tool_version: String,
    pub(in super::super) rustc_version: String,
    pub(in super::super) toolchain: String,
    pub(in super::super) profile_hash: String,
    pub(in super::super) config_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct WorkspaceOctetConfig {
    pub(in super::super) default_scope: Vec<String>,
    pub(in super::super) cargo_check_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct EffectiveOctetCommand {
    pub(in super::super) scope_args: Vec<String>,
    pub(in super::super) cargo_check_args: Vec<String>,
    pub(in super::super) output_format: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ExpectedMetadata {
    pub(in super::super) config_hash: String,
    pub(in super::super) profile_hash: String,
}
