//! Clap argument definitions for `molten contract` / `aspen policy contract`.
// r[impl molten.contracts.locked_cli_and_json_export]

/// Supported output formats for `molten contract export`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[octet::sealed_enum]
pub enum ContractFormat {
    /// Deterministic pretty-printed canonical JSON manifest with BLAKE3 digest pin.
    Json,
}

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum ContractCommand {
    /// Export or verify the locked CLI and JSON/Preserves envelope contract manifest.
    Export(ContractExportArgs),
}

#[derive(Debug, clap::Args)]
pub(crate) struct ContractExportArgs {
    /// Output serialization format (`json`).
    #[arg(long, value_enum, default_value = "json")]
    pub(crate) format: ContractFormat,
    /// Verify that the checked-in contract file matches the compiled CLI parser and schemas.
    #[arg(long)]
    pub(crate) check: bool,
    /// Path to the locked contract manifest inspected by `--check` (default:
    /// `contracts/molten-cli-contract.v1.json`).
    #[arg(long, default_value = super::model::DEFAULT_CONTRACT_PATH)]
    pub(crate) path: std::path::PathBuf,
    /// Write the exported contract atomically to this path instead of stdout.
    #[arg(long, conflicts_with = "check")]
    pub(crate) out: Option<std::path::PathBuf>,
}
