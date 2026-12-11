#[derive(Debug, clap::Args)]
pub(crate) struct EvidenceExportArgs {
    #[arg(long)]
    pub(crate) node: String,
    #[arg(long)]
    pub(crate) node_evidence: std::path::PathBuf,
    #[arg(long = "artifact")]
    pub(crate) artifacts: Vec<std::path::PathBuf>,
    #[arg(long = "log")]
    pub(crate) logs: Vec<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct DurabilityArgs {
    #[arg(long)]
    pub(crate) scenario: String,
    #[arg(long = "queued-control-ref")]
    pub(crate) queued_control_refs: Vec<String>,
    #[arg(long = "recovery-ref")]
    pub(crate) recovery_refs: Vec<String>,
    #[arg(long = "ledger-ref")]
    pub(crate) ledger_refs: Vec<String>,
    #[arg(long = "chunk-ref")]
    pub(crate) chunk_refs: Vec<String>,
    #[arg(long = "retention-ref")]
    pub(crate) retention_refs: Vec<String>,
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long = "caveat")]
    pub(crate) caveats: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct FaultCaseArgs {
    #[arg(long)]
    pub(crate) scenario: String,
    #[arg(long)]
    pub(crate) fault_kind: String,
    #[arg(long, default_value = "simulated")]
    pub(crate) injection: String,
    #[arg(long, default_value = "deny-before-side-effects")]
    pub(crate) expected_outcome: String,
    #[arg(long = "evidence-ref")]
    pub(crate) evidence_refs: Vec<String>,
    #[arg(long = "denial-ref")]
    pub(crate) denial_refs: Vec<String>,
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long, default_value = "simulated-fault")]
    pub(crate) replay_status: String,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long = "caveat")]
    pub(crate) caveats: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ResourceEnvelopeArgs {
    #[arg(long)]
    pub(crate) scenario: String,
    #[arg(long)]
    pub(crate) queue_depth: u64,
    #[arg(long)]
    pub(crate) max_queue_depth: u64,
    #[arg(long)]
    pub(crate) receipt_bytes: u64,
    #[arg(long)]
    pub(crate) max_receipt_bytes: u64,
    #[arg(long)]
    pub(crate) store_bytes: u64,
    #[arg(long)]
    pub(crate) max_store_bytes: u64,
    #[arg(long)]
    pub(crate) delivery_latency_ms: u64,
    #[arg(long)]
    pub(crate) max_delivery_latency_ms: u64,
    #[arg(long)]
    pub(crate) recovery_time_ms: u64,
    #[arg(long)]
    pub(crate) max_recovery_time_ms: u64,
    #[arg(long = "pressure-ref")]
    pub(crate) pressure_refs: Vec<String>,
    #[arg(long = "denial-ref")]
    pub(crate) denial_refs: Vec<String>,
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long = "caveat")]
    pub(crate) caveats: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct FaultMatrixArgs {
    #[arg(long)]
    pub(crate) scenario: String,
    #[arg(long = "fault-case")]
    pub(crate) fault_cases: Vec<std::path::PathBuf>,
    #[arg(long = "fault-kind")]
    pub(crate) fault_kinds: Vec<String>,
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long = "caveat")]
    pub(crate) caveats: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct RunReceiptArgs {
    #[arg(long)]
    pub(crate) topology: std::path::PathBuf,
    #[arg(long = "node-evidence")]
    pub(crate) node_evidence: Vec<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) scenario: String,
    #[arg(long, default_value = "none")]
    pub(crate) fault_profile: String,
    #[arg(long = "peer-ticket-ref")]
    pub(crate) peer_ticket_refs: Vec<String>,
    #[arg(long = "node-control-ref")]
    pub(crate) control_refs: Vec<String>,
    #[arg(long = "remote-service-ref")]
    pub(crate) remote_service_refs: Vec<String>,
    #[arg(long = "job-ref")]
    pub(crate) job_refs: Vec<String>,
    #[arg(long = "coordination-ref")]
    pub(crate) coordination_refs: Vec<String>,
    #[arg(long = "evidence-export")]
    pub(crate) evidence_exports: Vec<std::path::PathBuf>,
    #[arg(long = "fault-ref")]
    pub(crate) fault_refs: Vec<String>,
    #[arg(long = "durability-ref")]
    pub(crate) durability_refs: Vec<String>,
    #[arg(long = "resource-ref")]
    pub(crate) resource_refs: Vec<String>,
    #[arg(long, default_value = "pass")]
    pub(crate) decision: String,
    #[arg(long, default_value = "non-replayable-live-observations")]
    pub(crate) replay_status: String,
    #[arg(long = "diagnostic")]
    pub(crate) diagnostics: Vec<String>,
    #[arg(long = "log")]
    pub(crate) logs: Vec<std::path::PathBuf>,
    #[arg(long = "caveat")]
    pub(crate) caveats: Vec<String>,
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
}
