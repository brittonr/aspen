//! Primary `aspen` CLI Clap command tree with at most ten top-level nouns, strictly read-only
//! `aspen node status` via `NodeStateView`, `aspen dev build`, and zero `*Fixture*` or harness
//! commands.
// r[impl molten.operator_workflow.consolidated_cli_and_readonly_status]
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]

/// The ten canonical top-level nouns of the primary `aspen` CLI binary.
pub const ASPEN_TOP_LEVEL_NOUNS: [&str; 10] = [
    "dev",
    "node",
    "cluster",
    "actor",
    "dataspace",
    "world",
    "blob",
    "trace",
    "verify",
    "policy",
];

#[derive(Debug, clap::Parser)]
#[command(
    name = "aspen",
    version,
    about = "Aspen distributed runtime CLI (consolidated 10-noun operator & developer surface)"
)]
pub(super) struct AspenParser {
    #[command(subcommand)]
    pub(super) command: Option<AspenTop>,
}

/// Consolidated primary `aspen` CLI surface (exactly 10 top-level nouns, zero `*Fixture*`
/// commands).
#[derive(Debug, clap::Subcommand)]
pub(crate) enum AspenTop {
    /// Progressive local developer loop (`dev build`, `dev up`, `dev deploy`, `dev down`).
    Dev {
        #[command(subcommand)]
        command: crate::cli_dev::args::DevCommand,
    },
    /// Node lifecycle and strictly read-only status/observability (`node status` via
    /// `NodeStateView`).
    Node {
        #[command(subcommand)]
        command: AspenNodeCommand,
    },
    /// Bounded Nickel cluster initialization (`cluster init`) and single-use learner join.
    Cluster {
        #[command(subcommand)]
        command: AspenClusterCommand,
    },
    /// Hosted addressable actor operations.
    Actor {
        #[command(subcommand)]
        command: molten::addressable_actor::command::Subcommand,
    },
    /// Typed dataspace storage and detached federation verification.
    Dataspace {
        #[command(subcommand)]
        command: AspenDataspaceCommand,
    },
    /// World planning, inspection, checkpoints, diffs, promotion, and GC plans.
    World {
        #[command(subcommand)]
        command: crate::cli_world_operator::OperatorCommand,
    },
    /// Content-addressed chunk and blob storage, pinning, Iroh sync, and verification.
    Blob {
        #[command(subcommand)]
        command: crate::cli_chunk::Top,
    },
    /// Live flight-recorder capsule capture and offline empty-root time-travel debugging.
    Trace {
        #[command(subcommand)]
        command: crate::cli_trace::TraceCommand,
    },
    /// Network bind, source attestation, and production evidence verifiers.
    Verify {
        #[command(subcommand)]
        command: AspenVerifyCommand,
    },
    /// Production policy export/verification, Vault custody, and locked CLI contract export.
    Policy {
        #[command(subcommand)]
        command: AspenPolicyCommand,
    },
}

/// Production `aspen node` subcommands (excludes all `*Fixture*` commands; `status` is strictly
/// read-only via `NodeStateView`).
#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum AspenNodeCommand {
    /// Initialize a node state root with canonical configuration and identity receipts.
    Init(Box<crate::app::ops::host::command::base::Init>),
    /// Validate startup source-gate trust and start the node.
    Run(crate::app::ops::host::command::base::Run),
    /// Run the bounded supervised node control service.
    Serve(Box<crate::app::ops::host::command::base::Serve>),
    /// Strictly read-only node state-root status via `NodeStateView` (zero filesystem writes).
    Status(crate::cli_status::StatusArgs),
    /// Strictly read-only cluster, Raft, workload, and vault observability view.
    Top(crate::cli_top::TopArgs),
    /// Read-only listing of node control deliveries, pending requests, and processed receipts.
    ControlHistory(crate::app::ops::host::command::base::History),
    /// Stop an active node cleanly and emit a shutdown receipt.
    Stop(crate::app::ops::host::command::base::Stop),
    /// Read and render a canonical Preserves node artifact.
    Show(crate::app::ops::host::command::base::Show),
    /// Seal a signed `molten-node-source-trust-v2-mantle` startup trust record.
    SealMantleTrust(crate::app::ops::host::command::base::SealMantleTrust),
}

/// Production `aspen cluster` subcommands (excludes internal harness/fixture runners).
#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum AspenClusterCommand {
    /// Initialize a cluster from a bounded `<topology.ncl>` manifest or explicit `--node` flags.
    Init(Box<crate::cli_cluster::ops::args::Init>),
    /// Issue a single-use, cluster-bound join token for onboarding a non-voting learner.
    IssueJoinToken(Box<crate::cli_cluster::ops::args::IssueJoinToken>),
    /// Join a node into an initialized cluster by redeeming a single-use join token fail-closed.
    Join(Box<crate::cli_cluster::ops::args::Join>),
    /// Start an initialized cluster.
    Start(crate::cli_cluster::ops::args::Root),
    /// Inspect cluster status.
    Status(crate::cli_cluster::ops::args::Root),
    /// Stop an active cluster.
    Stop(crate::cli_cluster::ops::args::Root),
}

/// Production `aspen dataspace` subcommands (typed cells + detached verification, zero fixtures).
#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum AspenDataspaceCommand {
    /// Typed cell put/get/recipe/migrate/verify operations.
    Cell {
        #[command(subcommand)]
        command: crate::cli_storage::Command,
    },
    /// Verify a detached federated dataspace receiver root against a trusted context ref.
    VerifyDetached {
        #[arg(long)]
        receiver_root: std::path::PathBuf,
        #[arg(long)]
        trusted_context_ref: String,
    },
}

/// Production `aspen verify` subcommands.
#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum AspenVerifyCommand {
    /// Verify that a listener bind address is explicit unicast (never wildcard or port 0).
    Net(crate::cli_verify::VerifyNetArgs),
    /// Verify a signed source build attestation against its runtime binding.
    Attestation(crate::cli_source_binding::VerifyAttestation),
    /// Re-verify a production evidence bundle against an exported environment declaration.
    EvidenceBundle {
        #[arg(long)]
        bundle: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long)]
        root: std::path::PathBuf,
    },
    /// Re-verify evidence bundles against an exported production policy and declaration.
    PolicyEvidence {
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long = "bundle", required = true)]
        bundles: Vec<std::path::PathBuf>,
        #[arg(long)]
        root: std::path::PathBuf,
    },
    /// Verify an exported production policy against its declaration and startup source binding.
    ProductionPolicy {
        #[arg(long)]
        environment: String,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long)]
        source_binding_ref: String,
    },
}

/// Production `aspen policy` subcommands.
#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum AspenPolicyCommand {
    /// Lower one environment policy of a registration export to canonical packed Preserves.
    ExportProduction {
        #[arg(long)]
        registration: std::path::PathBuf,
        #[arg(long)]
        environment: String,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    /// Verify an exported production policy against its declaration and startup source binding.
    VerifyProduction {
        #[arg(long)]
        environment: String,
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long)]
        source_binding_ref: String,
    },
    /// Re-verify evidence bundles against an exported production policy and declaration.
    VerifyEvidence {
        #[arg(long)]
        policy: std::path::PathBuf,
        #[arg(long)]
        environment_declaration: std::path::PathBuf,
        #[arg(long = "bundle", required = true)]
        bundles: Vec<std::path::PathBuf>,
        #[arg(long)]
        root: std::path::PathBuf,
    },
    /// Aspen Vault authority secret custody and audit operations.
    Vault {
        #[command(subcommand)]
        command: crate::cli_vault::def::VaultCommand,
    },
    /// Export or check the locked CLI and JSON/Preserves envelope contract manifest.
    Contract {
        #[command(subcommand)]
        command: crate::cli_contract::input::ContractCommand,
    },
}
