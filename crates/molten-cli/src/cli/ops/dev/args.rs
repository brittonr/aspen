//! Clap argument definitions for the `dev` CLI noun.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum DevCommand {
    /// Start an isolated ephemeral local dev cluster over `DevTrustAnchor` (`<2s` cold startup).
    Up(Box<DevUp>),
    /// Tear down an ephemeral local dev cluster cleanly.
    Down(DevDown),
    /// Verify and deploy a Mantle bundle into a running local dev cluster.
    Deploy(Box<DevDeploy>),
    /// Inspect and verify a pinned Mantle bundle with canonical readback (zero cross-builds).
    Build(Box<DevBuild>),
}

#[derive(Debug, clap::Args)]
pub(crate) struct DevUp {
    /// Isolated root directory for the ephemeral dev cluster (`state/` and `keyring/`).
    #[arg(long = "root", alias = "state-root")]
    pub(crate) root: std::path::PathBuf,
    /// Number of ephemeral dev nodes to provision (`1..=16`, generates `dev-1..dev-N`).
    #[arg(long = "nodes")]
    pub(crate) nodes_count: Option<u16>,
    /// Explicit node identifiers to provision (alternative to `--nodes`; defaults to `dev-1`).
    #[arg(long = "node")]
    pub(crate) node_ids: Vec<String>,
    /// Ephemeral dev cluster slug bound into `DevTrustAnchor`.
    #[arg(long, default_value = "dev-local")]
    pub(crate) cluster_id: String,
    /// Explicit loopback-only listener (`127.0.0.1:<port>` or `[::1]:<port>`).
    #[arg(long)]
    pub(crate) listener: Option<String>,
    /// Reset existing ephemeral dev cluster state before initializing.
    #[arg(long)]
    pub(crate) force: bool,
    /// Emit structured JSON receipt instead of human-readable lines.
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct DevDown {
    /// Isolated root directory of the ephemeral dev cluster to tear down.
    #[arg(long = "root", alias = "state-root")]
    pub(crate) root: std::path::PathBuf,
    /// Emit structured JSON receipt instead of human-readable lines.
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct DevDeploy {
    /// Isolated root directory of the running ephemeral dev cluster.
    #[arg(long = "root", alias = "state-root")]
    pub(crate) root: std::path::PathBuf,
    /// Path to the pinned Mantle materialization bundle JSON to verify and deploy.
    #[arg(long)]
    pub(crate) bundle: std::path::PathBuf,
    /// Optional target actor slug (defaults to the verified bundle's `name`).
    #[arg(long)]
    pub(crate) actor: Option<String>,
    /// Optional explicit dev wire token (`aspen.trust.dev-ephemeral.v1:...`).
    #[arg(long)]
    pub(crate) wire_token: Option<String>,
    /// Emit structured JSON receipt instead of human-readable lines.
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct DevBuild {
    /// Path to a pinned Mantle materialization bundle JSON
    /// (`mantle-wasm-component-materialization-bundle-v1`).
    #[arg(long)]
    pub(crate) bundle: Option<std::path::PathBuf>,
    /// Path to a Mantle build manifest file or bundle directory containing
    /// `materialization-bundle.json`.
    #[arg(long)]
    pub(crate) manifest: Option<std::path::PathBuf>,
    /// Optional file path where the canonical `dev-mantle-build-receipt-v1` JSON will be written.
    #[arg(long)]
    pub(crate) out: Option<std::path::PathBuf>,
    /// Emit structured JSON receipt instead of human-readable lines.
    #[arg(long)]
    pub(crate) json: bool,
}
