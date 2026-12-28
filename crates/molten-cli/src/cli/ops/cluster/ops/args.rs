#[derive(Debug, clap::Subcommand)]
pub(crate) enum Command {
    Init(Init),
    /// Issue a single-use, cluster-bound join token for onboarding a new node.
    IssueJoinToken(IssueJoinToken),
    /// Join a node into an initialized cluster by redeeming a single-use join token fail-closed.
    Join(Join),
    Start(Root),
    Status(Root),
    Stop(Root),
    HarnessRun(HarnessRun),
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
    #[arg(long)]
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
    #[arg(long)]
    pub(super) out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Join {
    #[arg(long)]
    pub(super) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(super) token_file: std::path::PathBuf,
    #[arg(long)]
    pub(super) node_id: String,
    #[arg(long)]
    pub(super) cluster_id: String,
    #[arg(long)]
    pub(super) cluster_secret_ref: String,
    #[arg(long)]
    pub(super) now_epoch: Option<u64>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Init {
    #[arg(long)]
    pub(super) state_root: std::path::PathBuf,
    #[arg(long = "node")]
    pub(super) nodes: Vec<String>,
    #[arg(long)]
    pub(super) force: bool,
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
