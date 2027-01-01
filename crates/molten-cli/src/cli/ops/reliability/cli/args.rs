#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub enum Command {
    Adapter {
        #[arg(long)]
        request: std::path::PathBuf,
        #[arg(long)]
        response: std::path::PathBuf,
        #[arg(long)]
        authority_root: std::path::PathBuf,
        #[arg(long)]
        client_key: std::path::PathBuf,
    },
    Generate {
        #[arg(long)]
        profile: std::path::PathBuf,
        #[arg(long)]
        plan: std::path::PathBuf,
        #[arg(long)]
        metadata: Option<std::path::PathBuf>,
    },
    Check {
        #[arg(long)]
        checker: std::path::PathBuf,
        #[arg(long)]
        history: std::path::PathBuf,
        #[arg(long)]
        work_root: std::path::PathBuf,
        #[arg(long)]
        report: std::path::PathBuf,
    },
    Import {
        #[arg(long)]
        expected: std::path::PathBuf,
        #[arg(long)]
        evidence: std::path::PathBuf,
        #[arg(long)]
        checker: std::path::PathBuf,
        #[arg(long)]
        reference_checker: Option<std::path::PathBuf>,
        #[arg(long)]
        work_root: std::path::PathBuf,
        #[arg(long)]
        ledger: std::path::PathBuf,
        #[arg(long)]
        receipt: std::path::PathBuf,
    },
    Intake {
        #[arg(long)]
        campaign: std::path::PathBuf,
        #[arg(long)]
        fault: std::path::PathBuf,
        #[arg(long)]
        checker: std::path::PathBuf,
        #[arg(long)]
        reference_checker: Option<std::path::PathBuf>,
        #[arg(long)]
        identities: std::path::PathBuf,
        #[arg(long)]
        expected_out: std::path::PathBuf,
        #[arg(long)]
        evidence_out: std::path::PathBuf,
    },
    Compare {
        #[arg(long)]
        profiles: std::path::PathBuf,
        #[arg(long)]
        report: std::path::PathBuf,
    },
    Provision {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        operator_key: std::path::PathBuf,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        grant: std::path::PathBuf,
        #[arg(long)]
        probe_key: std::path::PathBuf,
    },
    VerifyReadiness {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        node_id: String,
        #[arg(long)]
        source_binding_ref: String,
        #[arg(long)]
        startup_receipt: std::path::PathBuf,
        #[arg(long)]
        health_receipt: std::path::PathBuf,
        #[arg(long)]
        endpoint_proof: std::path::PathBuf,
    },
    Service {
        #[command(subcommand)]
        command: ServiceCommand,
    },
    MechanismProfile {
        #[arg(long)]
        input: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    ExperimentalConfig {
        #[arg(long)]
        input: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    LiveAuthority {
        #[arg(long)]
        cohort: std::path::PathBuf,
        #[arg(long)]
        keys: std::path::PathBuf,
        #[arg(long)]
        node: Option<String>,
        #[arg(long)]
        controller: bool,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    TransportKey {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        key: std::path::PathBuf,
    },
    /// Lower one environment policy of the registration export to canonical packed Preserves.
    ProductionPolicyExport {
        #[arg(long)]
        registration: std::path::PathBuf,
        #[arg(long)]
        environment: String,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    /// Verify an exported policy against its declaration and decide on one startup source binding.
    VerifyProductionPolicy {
        #[arg(long)]
        environment: String,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        /// The startup source binding ref (BLAKE3 of `binding.json`) of the runtime to decide for.
        #[arg(long)]
        source_binding_ref: String,
    },
    /// Run one denial-mode cohort campaign (`molten.live-cohort-campaign.v1`); `--dry-run` drives
    /// the in-memory cohort and contacts no host.
    Campaign {
        #[arg(long)]
        config: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// Assemble a `molten.production-evidence-bundle.v1`, authenticated against the exported
    /// environment declaration's keys, and print `evidence.<class>`.
    EvidenceBundle {
        #[arg(long)]
        input: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long)]
        root: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    /// Re-verify a bundle against its artifacts and the environment declaration's keys and print
    /// `evidence.<class>`.
    VerifyEvidenceBundle {
        #[arg(long)]
        bundle: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long)]
        root: std::path::PathBuf,
    },
    /// Re-verify bundles against the policy's environment declaration and check they are exactly
    /// the evidence an exported policy binds, each assembled for its environment and startup
    /// source binding.
    VerifyPolicyEvidence {
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long = "bundle", required = true)]
        bundles: Vec<std::path::PathBuf>,
        #[arg(long)]
        root: std::path::PathBuf,
    },
}

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub enum ServiceCommand {
    Init {
        #[arg(long)]
        state_root: std::path::PathBuf,
    },
    Serve {
        #[arg(long)]
        state_root: std::path::PathBuf,
    },
    Status {
        #[arg(long)]
        state_root: std::path::PathBuf,
    },
    Stop {
        #[arg(long)]
        state_root: std::path::PathBuf,
    },
}
