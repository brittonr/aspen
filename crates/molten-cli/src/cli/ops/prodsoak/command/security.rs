#[derive(Debug, clap::Args)]
pub(crate) struct ThreatModelArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) model_name: String,
    #[arg(long = "threat")]
    pub(crate) threat_entries: Vec<String>,
    #[arg(long = "mapped-gate-ref")]
    pub(crate) mapped_gate_refs: Vec<String>,
    #[arg(long = "drill-ref")]
    pub(crate) drill_refs: Vec<String>,
    #[arg(long = "negative-suite-ref")]
    pub(crate) negative_suite_refs: Vec<String>,
    #[arg(long = "unresolved-risk-ref")]
    pub(crate) unresolved_risk_refs: Vec<String>,
    #[arg(long = "pilot-consequence-ref")]
    pub(crate) pilot_consequence_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct SecurityDrillArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) drill_kind: String,
    #[arg(long)]
    pub(crate) scenario: String,
    #[arg(long = "pass-evidence-ref")]
    pub(crate) pass_evidence_refs: Vec<String>,
    #[arg(long = "denial-ref")]
    pub(crate) denial_refs: Vec<String>,
    #[arg(long = "cleanup-ref")]
    pub(crate) cleanup_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct RedactionAuditArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) audit_name: String,
    #[arg(long = "surface-ref")]
    pub(crate) surface_refs: Vec<String>,
    #[arg(long = "redaction-ref")]
    pub(crate) redaction_refs: Vec<String>,
    #[arg(long = "reveal-gate-ref")]
    pub(crate) reveal_gate_refs: Vec<String>,
    #[arg(long = "plaintext-denial-ref")]
    pub(crate) plaintext_denial_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct SupplyChainReviewArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) review_name: String,
    #[arg(long = "release-ref")]
    pub(crate) release_refs: Vec<String>,
    #[arg(long = "source-gate-ref")]
    pub(crate) source_gate_refs: Vec<String>,
    #[arg(long = "provenance-ref")]
    pub(crate) provenance_refs: Vec<String>,
    #[arg(long = "build-verify-ref")]
    pub(crate) build_verify_refs: Vec<String>,
    #[arg(long = "signed-keyring-ref")]
    pub(crate) signed_keyring_refs: Vec<String>,
    #[arg(long = "sensitive-artifact-ref")]
    pub(crate) sensitive_artifact_refs: Vec<String>,
    #[arg(long = "mismatch-denial-ref")]
    pub(crate) mismatch_denial_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct BoundaryNegativeSuiteArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) suite_name: String,
    #[arg(long = "preserves-parser-ref")]
    pub(crate) preserves_parser_refs: Vec<String>,
    #[arg(long = "receipt-validator-ref")]
    pub(crate) receipt_validator_refs: Vec<String>,
    #[arg(long = "source-gate-ref")]
    pub(crate) source_gate_refs: Vec<String>,
    #[arg(long = "repro-bundle-ref")]
    pub(crate) repro_bundle_refs: Vec<String>,
    #[arg(long = "node-ingress-ref")]
    pub(crate) node_ingress_refs: Vec<String>,
    #[arg(long = "provenance-ref")]
    pub(crate) provenance_refs: Vec<String>,
    #[arg(long = "plugin-hostcall-ref")]
    pub(crate) plugin_hostcall_refs: Vec<String>,
    #[arg(long = "malformed-denial-ref")]
    pub(crate) malformed_denial_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct IncidentResponseDrillArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) incident_kind: String,
    #[arg(long)]
    pub(crate) scenario: String,
    #[arg(long = "detection-ref")]
    pub(crate) detection_refs: Vec<String>,
    #[arg(long = "containment-ref")]
    pub(crate) containment_refs: Vec<String>,
    #[arg(long = "recovery-ref")]
    pub(crate) recovery_refs: Vec<String>,
    #[arg(long = "next-step-ref")]
    pub(crate) next_step_refs: Vec<String>,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct SecurityReadinessReportArgs {
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long)]
    pub(crate) report_name: String,
    #[arg(long = "threat-model-ref")]
    pub(crate) threat_model_refs: Vec<String>,
    #[arg(long = "supply-chain-ref")]
    pub(crate) supply_chain_refs: Vec<String>,
    #[arg(long = "drill-ref")]
    pub(crate) drill_refs: Vec<String>,
    #[arg(long = "redaction-audit-ref")]
    pub(crate) redaction_audit_refs: Vec<String>,
    #[arg(long = "boundary-suite-ref")]
    pub(crate) boundary_suite_refs: Vec<String>,
    #[arg(long = "incident-response-ref")]
    pub(crate) incident_response_refs: Vec<String>,
    #[arg(long = "unresolved-risk-ref")]
    pub(crate) unresolved_risk_refs: Vec<String>,
    #[arg(long)]
    pub(crate) pilot_recommendation: String,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}
