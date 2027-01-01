use super::*;

pub(super) type FilePath = std::path::PathBuf;
pub(super) type Outcome<T> = molten::failures::Result<T>;

pub(super) const COVERAGE_FIELDS: usize = 5;
pub(super) const EXEMPTION_FIELDS: usize = 3;
pub(super) const JUNIT_TESTS_ATTRIBUTE: &str = "tests";
pub(super) const JUNIT_FAILURES_ATTRIBUTE: &str = "failures";
pub(super) const JUNIT_ERRORS_ATTRIBUTE: &str = "errors";
pub(super) const JUNIT_SKIPPED_ATTRIBUTE: &str = "skipped";
pub(super) const JUNIT_QUOTE: char = '"';
pub(super) const NEXTEST_PROFILE_TABLE: &str = "profile";
pub(super) const NEXTEST_INHERITS_FIELD: &str = "inherits";
pub(super) const NEXTEST_DEFAULT_FILTER_FIELD: &str = "default-filter";
pub(super) const NEXTEST_RETRIES_FIELD: &str = "retries";
pub(super) const NEXTEST_FLAKY_RESULT_FIELD: &str = "flaky-result";
pub(super) const NEXTEST_JUNIT_TABLE: &str = "junit";
pub(super) const NEXTEST_JUNIT_PATH_FIELD: &str = "path";
pub(super) const NEXTEST_ZERO_RETRIES: i64 = 0;
pub(super) const MAX_NEXTEST_PROFILE_INHERITANCE_DEPTH: usize = 16;
pub(super) const NEXTEST_FLAKY_PASS: &str = "pass";
pub(super) const DIAGNOSTIC_JOIN_SEPARATOR: &str = "; ";
pub(super) const CONFIG_LINT_FILES: &[(&str, bool)] = &[
    (".pre-commit-config.yaml", true),
    ("flake.nix", true),
    ("rust-toolchain.toml", true),
    ("README.md", true),
    ("docs/proof-workflow.md", true),
];
pub(super) const CARGO_SOURCE_PREFIX: &str = "git+https://github.com/OnixResearch/";
pub(super) const NIX_SOURCE_PREFIX: &str = "https://github.com/OnixResearch/";
pub(super) const SOURCE_REVISION_SEPARATOR: char = '#';
pub(super) const GIT_SUFFIX: &str = ".git";
pub(super) const TOML_QUOTE: char = '"';
pub(super) const EFFECTIVE_CONFIG_FIELD_PARTS: usize = 5;
pub(super) const EFFECTIVE_CONFIG_FIELD_SEPARATOR: char = '|';
pub(super) const EFFECTIVE_CONFIG_CAVEAT_SEPARATOR: char = ',';
pub(super) const EFFECTIVE_CONFIG_NONE_REF: &str = "none";

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum TraceabilityCommand {
    Scan {
        #[arg(long, default_value = ".")]
        root: FilePath,
        #[arg(long)]
        changed_only: bool,
        /// Restrict the scan to these requirement IDs; each must exist in the scanned spec tree.
        #[arg(long = "requirement")]
        requirements: Vec<String>,
        #[arg(long = "coverage")]
        coverage: Vec<String>,
        #[arg(long = "exemption")]
        exemptions: Vec<String>,
        #[arg(long = "receipt")]
        receipts: Vec<FilePath>,
        #[arg(long = "require-receipt-backed")]
        require_receipt_backed: bool,
        #[arg(long)]
        out: Option<FilePath>,
        #[arg(long = "summary-out")]
        summary_out: Option<FilePath>,
        #[arg(long = "readback-out")]
        readback_out: Option<FilePath>,
    },
    VerificationRun(VerificationRunCommandInput),
    CiRunReceipt(CiRunReceiptCommandInput),
    NextestProfileMatrix {
        #[arg(long = "nextest-config")]
        nextest_config: FilePath,
        #[arg(long)]
        out: Option<FilePath>,
        #[arg(long = "summary-out")]
        summary_out: Option<FilePath>,
    },
    ConfigLint {
        #[arg(long, default_value = ".")]
        root: FilePath,
        #[arg(long)]
        out: Option<FilePath>,
        #[arg(long = "summary-out")]
        summary_out: Option<FilePath>,
    },
    EffectiveConfig {
        #[arg(long = "profile-ref")]
        profile_refs: Vec<String>,
        #[arg(long = "field")]
        fields: Vec<String>,
        #[arg(long = "release-mode")]
        release_mode: bool,
        #[arg(long)]
        out: Option<FilePath>,
        #[arg(long = "summary-out")]
        summary_out: Option<FilePath>,
    },
    ContextProfile(ContextProfileCommandInput),
}

pub(crate) fn run_traceability_command(command: TraceabilityCommand) -> Outcome<()> {
    match command {
        TraceabilityCommand::Scan {
            root,
            changed_only,
            requirements,
            coverage,
            exemptions,
            receipts,
            require_receipt_backed,
            out,
            summary_out,
            readback_out,
        } => run_workspace_check(ScanInput {
            root,
            changed_only,
            requirements,
            coverage,
            exemptions,
            receipts,
            require_receipt_backed,
            out,
            summary_out,
            readback_out,
        }),
        TraceabilityCommand::VerificationRun(input) => run_verification_run(input),
        TraceabilityCommand::CiRunReceipt(input) => run_ci_run_receipt(input),
        TraceabilityCommand::NextestProfileMatrix {
            nextest_config,
            out,
            summary_out,
        } => run_nextest_profile_matrix(NextestProfileMatrixCommandInput {
            nextest_config,
            out,
            summary_out,
        }),
        TraceabilityCommand::ConfigLint { root, out, summary_out } => {
            run_config_lint(ConfigLintCommandInput { root, out, summary_out })
        }
        TraceabilityCommand::EffectiveConfig {
            profile_refs,
            fields,
            release_mode,
            out,
            summary_out,
        } => run_effective_config(EffectiveConfigCommandInput {
            profile_refs,
            fields,
            release_mode,
            out,
            summary_out,
        }),
        TraceabilityCommand::ContextProfile(input) => run_context_profile(input),
    }
}

pub(super) struct ScanInput {
    pub(super) root: FilePath,
    pub(super) changed_only: bool,
    pub(super) requirements: Vec<String>,
    pub(super) coverage: Vec<String>,
    pub(super) exemptions: Vec<String>,
    pub(super) receipts: Vec<FilePath>,
    pub(super) require_receipt_backed: bool,
    pub(super) out: Option<FilePath>,
    pub(super) summary_out: Option<FilePath>,
    pub(super) readback_out: Option<FilePath>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct VerificationRunCommandInput {
    #[arg(long)]
    pub(super) requirement: String,
    #[arg(long = "coverage-kind")]
    pub(super) coverage_kind: String,
    #[arg(long)]
    pub(super) target: String,
    #[arg(long = "argv")]
    pub(super) argv: Vec<String>,
    #[arg(long = "profile-ref")]
    pub(super) profile_ref: String,
    #[arg(long = "toolchain-ref")]
    pub(super) toolchain_refs: Vec<String>,
    #[arg(long = "exit-status")]
    pub(super) exit_status: i64,
    #[arg(long = "stdout-ref")]
    pub(super) stdout_ref: String,
    #[arg(long = "stderr-ref")]
    pub(super) stderr_ref: String,
    #[arg(long = "artifact-ref")]
    pub(super) artifact_refs: Vec<String>,
    #[arg(long)]
    pub(super) out: Option<FilePath>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct CiRunReceiptCommandInput {
    #[arg(long = "source-marker")]
    pub(super) source_marker: String,
    #[arg(long = "profile-id")]
    pub(super) profile_id: String,
    #[arg(long = "command-surface")]
    pub(super) command_surface: String,
    #[arg(long = "nextest-config")]
    pub(super) nextest_config: FilePath,
    #[arg(long = "cargo-metadata")]
    pub(super) cargo_metadata: FilePath,
    #[arg(long = "binaries-metadata")]
    pub(super) binaries_metadata: FilePath,
    #[arg(long)]
    pub(super) junit: FilePath,
    #[arg(long, default_value = "pass")]
    pub(super) decision: String,
    #[arg(long = "caveat")]
    pub(super) caveats: Vec<String>,
    #[arg(long)]
    pub(super) out: Option<FilePath>,
}

pub(super) struct NextestProfileMatrixCommandInput {
    pub(super) nextest_config: FilePath,
    pub(super) out: Option<FilePath>,
    pub(super) summary_out: Option<FilePath>,
}

pub(super) struct ConfigLintCommandInput {
    pub(super) root: FilePath,
    pub(super) out: Option<FilePath>,
    pub(super) summary_out: Option<FilePath>,
}

pub(super) struct EffectiveConfigCommandInput {
    pub(super) profile_refs: Vec<String>,
    pub(super) fields: Vec<String>,
    pub(super) release_mode: bool,
    pub(super) out: Option<FilePath>,
    pub(super) summary_out: Option<FilePath>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ContextProfileCommandInput {
    #[arg(long = "profile-id")]
    pub(super) profile_id: String,
    #[arg(long = "profile-tier", default_value = "local")]
    pub(super) profile_tier: String,
    #[arg(long = "allowed-operation")]
    pub(super) allowed_operations: Vec<String>,
    #[arg(long)]
    pub(super) operation: String,
    #[arg(long = "policy-ref")]
    pub(super) policy_refs: Vec<String>,
    #[arg(long = "authority-ref")]
    pub(super) authority_refs: Vec<String>,
    #[arg(long = "resource-ref")]
    pub(super) resource_refs: Vec<String>,
    #[arg(long = "evidence-ref")]
    pub(super) evidence_refs: Vec<String>,
    #[arg(long = "retention-ref")]
    pub(super) retention_refs: Vec<String>,
    #[arg(long = "override-authority-ref")]
    pub(super) override_authority_refs: Vec<String>,
    #[arg(long = "override-evidence-ref")]
    pub(super) override_evidence_refs: Vec<String>,
    #[arg(long = "require-policy")]
    pub(super) require_policy: bool,
    #[arg(long = "require-authority")]
    pub(super) require_authority: bool,
    #[arg(long = "require-resource")]
    pub(super) require_resource: bool,
    #[arg(long = "require-evidence")]
    pub(super) require_evidence: bool,
    #[arg(long = "require-retention")]
    pub(super) require_retention: bool,
    #[arg(long)]
    pub(super) out: Option<FilePath>,
    #[arg(long = "summary-out")]
    pub(super) summary_out: Option<FilePath>,
}
