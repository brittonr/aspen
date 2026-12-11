#[derive(Debug, clap::Args)]
pub(crate) struct DeploymentProfileArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) profile_name: String,
    #[arg(long, default_value = "molten.prod-ops.deployment-profile.v1")]
    pub(crate) schema_id: String,
    #[arg(long, default_value_t = 1)]
    pub(crate) schema_version: u64,
    #[arg(long, default_value = "nickel")]
    pub(crate) source_language: String,
    #[arg(long)]
    pub(crate) profile_identity: Option<String>,
    #[arg(long)]
    pub(crate) profile_ref: String,
    #[arg(long = "state-layout-ref")]
    pub(crate) state_layout_refs: Vec<String>,
    #[arg(long = "required-adapter-ref")]
    pub(crate) required_adapter_refs: Vec<String>,
    #[arg(long = "source-gate-ref")]
    pub(crate) source_gate_refs: Vec<String>,
    #[arg(long = "resource-limit-ref")]
    pub(crate) resource_limit_refs: Vec<String>,
    #[arg(long = "redaction-setting-ref")]
    pub(crate) redaction_setting_refs: Vec<String>,
    #[arg(long = "live-transport-ref")]
    pub(crate) live_transport_refs: Vec<String>,
    #[arg(long = "startup-expectation-ref")]
    pub(crate) startup_expectation_refs: Vec<String>,
    #[arg(long = "shutdown-expectation-ref")]
    pub(crate) shutdown_expectation_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct BackupRestoreDrillArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) drill_name: String,
    #[arg(long = "ledger-ref")]
    pub(crate) ledger_refs: Vec<String>,
    #[arg(long = "redb-ref")]
    pub(crate) redb_refs: Vec<String>,
    #[arg(long = "chunk-ref")]
    pub(crate) chunk_refs: Vec<String>,
    #[arg(long = "identity-ref")]
    pub(crate) identity_refs: Vec<String>,
    #[arg(long = "retention-pin-ref")]
    pub(crate) retention_pin_refs: Vec<String>,
    #[arg(long = "source-gate-ref")]
    pub(crate) source_gate_refs: Vec<String>,
    #[arg(long = "restore-verification-ref")]
    pub(crate) restore_verification_refs: Vec<String>,
    #[arg(long = "tamper-denial-ref")]
    pub(crate) tamper_denial_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct UpgradeRollbackDrillArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) plan_name: String,
    #[arg(long = "migration-ref")]
    pub(crate) migration_refs: Vec<String>,
    #[arg(long = "smoke-ref")]
    pub(crate) smoke_refs: Vec<String>,
    #[arg(long = "rollback-eligibility-ref")]
    pub(crate) rollback_eligibility_refs: Vec<String>,
    #[arg(long = "irreversible-exclusion-ref")]
    pub(crate) irreversible_exclusion_refs: Vec<String>,
    #[arg(long = "post-rollback-ref")]
    pub(crate) post_rollback_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ObservabilitySloArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) snapshot_name: String,
    #[arg(long = "adapter-health-ref")]
    pub(crate) adapter_health_refs: Vec<String>,
    #[arg(long)]
    pub(crate) queue_depth: u64,
    #[arg(long)]
    pub(crate) max_queue_depth: u64,
    #[arg(long = "control-loop-ref")]
    pub(crate) control_loop_refs: Vec<String>,
    #[arg(long = "resource-pressure-ref")]
    pub(crate) resource_pressure_refs: Vec<String>,
    #[arg(long = "retention-drift-ref")]
    pub(crate) retention_drift_refs: Vec<String>,
    #[arg(long = "source-gate-freshness-ref")]
    pub(crate) source_gate_freshness_refs: Vec<String>,
    #[arg(long = "live-transport-ref")]
    pub(crate) live_transport_refs: Vec<String>,
    #[arg(long = "import-export-failure-ref")]
    pub(crate) import_export_failure_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct RunbookCheckArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) runbook_name: String,
    #[arg(long)]
    pub(crate) operation: String,
    #[arg(long = "canonical-artifact-ref")]
    pub(crate) canonical_artifact_refs: Vec<String>,
    #[arg(long = "denial-fixture-ref")]
    pub(crate) denial_fixture_refs: Vec<String>,
    #[arg(long = "auxiliary-log-ref")]
    pub(crate) auxiliary_log_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct PilotDecisionArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) scope: String,
    #[arg(long = "allowed-workload")]
    pub(crate) allowed_workloads: Vec<String>,
    #[arg(long = "denied-workload")]
    pub(crate) denied_workloads: Vec<String>,
    #[arg(long = "rollback-trigger")]
    pub(crate) rollback_triggers: Vec<String>,
    #[arg(long = "stop-condition")]
    pub(crate) stop_conditions: Vec<String>,
    #[arg(long = "operator-review-ref")]
    pub(crate) operator_review_refs: Vec<String>,
    #[arg(long = "caveat")]
    pub(crate) caveats: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ReleaseCandidateGateArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) candidate: String,
    #[arg(long)]
    pub(crate) source_ref: String,
    #[arg(long = "rust-validation-binding", value_name = "ARTIFACT_REF@SOURCE_REF")]
    pub(crate) rust_validation_bindings: Vec<String>,
    #[arg(long = "nextest-binding", value_name = "ARTIFACT_REF@SOURCE_REF")]
    pub(crate) nextest_bindings: Vec<String>,
    #[arg(long = "nix-check-binding", value_name = "ARTIFACT_REF@SOURCE_REF")]
    pub(crate) nix_check_bindings: Vec<String>,
    #[arg(long = "cairn-validation-binding", value_name = "ARTIFACT_REF@SOURCE_REF")]
    pub(crate) cairn_validation_bindings: Vec<String>,
    #[arg(long = "octet-binding", value_name = "ARTIFACT_REF@SOURCE_REF")]
    pub(crate) octet_bindings: Vec<String>,
    #[arg(long = "dogfood-binding", value_name = "ARTIFACT_REF@SOURCE_REF")]
    pub(crate) dogfood_bindings: Vec<String>,
    #[arg(long = "bundle-verify-binding", value_name = "ARTIFACT_REF@SOURCE_REF")]
    pub(crate) bundle_verify_bindings: Vec<String>,
    #[arg(long = "promotion-binding", value_name = "ARTIFACT_REF@SOURCE_REF")]
    pub(crate) promotion_bindings: Vec<String>,
    #[arg(long = "export-verify-binding", value_name = "ARTIFACT_REF@SOURCE_REF")]
    pub(crate) export_verify_bindings: Vec<String>,
    #[arg(long, default_value = "source-remediated-zero")]
    pub(crate) source_gate_status: String,
    #[arg(long = "source-gate-caveat")]
    pub(crate) source_gate_caveats: Vec<String>,
    #[arg(long = "pilot-decision-binding", value_name = "ARTIFACT_REF@SOURCE_REF")]
    pub(crate) pilot_decision_bindings: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}
