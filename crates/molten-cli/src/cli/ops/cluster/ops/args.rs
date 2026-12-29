//! Clap argument definitions for `cluster` CLI subcommands.

use super::topology::MAX_CLUSTER_TOPOLOGY_BYTES;

#[derive(Debug, clap::Subcommand)]
pub(crate) enum Command {
    /// Initialize a cluster from explicit `--node` flags or a bounded `<topology.ncl>` manifest.
    Init(Box<Init>),
    /// Issue a single-use, cluster-bound join token for onboarding a non-voting peer.
    IssueJoinToken(Box<IssueJoinToken>),
    /// Join a node into an initialized cluster by redeeming a single-use join token fail-closed.
    Join(Box<Join>),
    Start(Root),
    Status(Root),
    Stop(Root),
    HarnessRun(Box<HarnessRun>),
    HarnessVerify(HarnessVerify),
    FabricTransportRun(FabricTransportRun),
    FabricTransportVerify(FabricTransportVerify),
    #[command(name = "fabric-transport-listener-child", hide = true)]
    FabricTransportListenerChild(FabricTransportChild),
    #[command(name = "fabric-transport-client-child", hide = true)]
    FabricTransportClientChild(FabricTransportChild),
}

#[derive(Debug, clap::Args)]
pub(crate) struct IssueJoinToken {
    #[arg(long, alias = "audience")]
    pub(super) cluster_id: String,
    #[arg(long)]
    pub(super) token_id: String,
    #[arg(long, default_value = "learner")]
    pub(super) role: String,
    #[arg(long)]
    pub(super) expires_at_epoch: u64,
    #[arg(long)]
    pub(super) nonce_blake3: String,
    #[arg(long)]
    pub(super) issuer_ref: String,
    #[arg(long)]
    pub(super) cluster_secret_ref: String,
    /// Target endpoint for C5 bound wire `JoinToken` (`aspen.join-token.v2:...`).
    #[arg(long)]
    pub(super) target_endpoint: Option<String>,
    /// Cluster configuration epoch bound into a C5 wire `JoinToken`.
    #[arg(long)]
    pub(super) config_epoch: Option<u64>,
    /// Trust wire domain for a C5 wire `JoinToken` (defaults to `aspen.trust.production.v1`).
    #[arg(long)]
    pub(super) wire_domain: Option<String>,
    #[arg(long)]
    pub(super) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Join {
    /// Inline C5 wire join token (`aspen.join-token.v2:...`) or path to a token file.
    #[arg(value_name = "JOIN_TOKEN")]
    pub(super) join_token: Option<String>,
    #[arg(long, alias = "root")]
    pub(super) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(super) token_file: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(super) node_id: String,
    #[arg(long, alias = "audience")]
    pub(super) cluster_id: String,
    #[arg(long)]
    pub(super) cluster_secret_ref: String,
    /// Expected target endpoint for C5 bound `JoinToken` verification.
    #[arg(long)]
    pub(super) target_endpoint: Option<String>,
    /// Expected cluster configuration epoch for C5 bound `JoinToken` verification.
    #[arg(long)]
    pub(super) config_epoch: Option<u64>,
    /// Expected trust wire domain (defaults to `aspen.trust.production.v1`).
    #[arg(long)]
    pub(super) wire_domain: Option<String>,
    /// Explicitly rejected fail-closed: `cluster join` never confers Raft voter promotion.
    #[arg(long)]
    pub(super) promote_voter: bool,
    #[arg(long)]
    pub(super) now_epoch: Option<u64>,
    #[arg(long)]
    pub(super) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Init {
    /// Optional bounded Nickel cluster topology manifest (`<topology.ncl>`).
    #[arg(value_name = "TOPOLOGY_NCL")]
    pub(crate) topology: Option<std::path::PathBuf>,
    #[arg(long, alias = "root")]
    pub(crate) state_root: Option<std::path::PathBuf>,
    #[arg(long = "node")]
    pub(crate) nodes: Vec<String>,
    /// Maximum byte ceiling enforced when loading `<topology.ncl>`.
    #[arg(long, default_value_t = MAX_CLUSTER_TOPOLOGY_BYTES)]
    pub(crate) max_topology_bytes: u64,
    #[arg(long)]
    pub(crate) json: bool,
    #[arg(long)]
    pub(crate) force: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Root {
    #[arg(long)]
    pub(super) state_root: std::path::PathBuf,
}

#[derive(Debug, clap::Args)]
pub(crate) struct HarnessRun {
    #[arg(long)]
    pub(super) fixture: std::path::PathBuf,
    #[arg(long)]
    pub(super) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(super) run_dir: std::path::PathBuf,
    #[arg(long)]
    pub(super) node_binary: Option<std::path::PathBuf>,
    /// Independently provisioned startup source trust installed in every node root after init.
    #[arg(long)]
    pub(super) source_trust: Option<std::path::PathBuf>,
    #[arg(long, default_value_t = molten::cluster_harness::DEFAULT_CLUSTER_CHILD_TIMEOUT_MS)]
    pub(super) child_timeout_ms: u64,
    #[arg(long)]
    pub(super) force: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct HarnessVerify {
    #[arg(long)]
    pub(super) run_dir: std::path::PathBuf,
}

#[derive(Debug, clap::Args)]
pub(crate) struct FabricTransportRun {
    #[arg(long)]
    pub(super) run_dir: std::path::PathBuf,
    #[arg(long)]
    pub(super) process_binary: Option<std::path::PathBuf>,
    #[arg(long, default_value_t = molten::cluster_harness::DEFAULT_DISTINCT_PROCESS_TIMEOUT_MS)]
    pub(super) child_timeout_ms: u64,
    #[arg(long)]
    pub(super) force: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct FabricTransportVerify {
    #[arg(long)]
    pub(super) run_dir: std::path::PathBuf,
}

#[derive(Debug, clap::Args)]
pub(crate) struct FabricTransportChild {
    #[arg(long)]
    pub(super) run_dir: std::path::PathBuf,
}
