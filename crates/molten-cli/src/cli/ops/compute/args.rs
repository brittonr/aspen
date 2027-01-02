/// Subcommands under `molten compute`.
#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum ComputeCommand {
    /// Probe live host hardware and emit canonical compute offers (strictly read-only).
    Offers(ComputeOffersArgs),
    /// Reserve host compute capacity and compute a fail-closed isolation plan.
    Reserve(ComputeReserveArgs),
    /// Execute a bounded command inside an active compute reservation lease.
    Exec(ComputeExecArgs),
    /// Immediately release an active compute reservation lease and tear down its cgroup.
    Release(ComputeReleaseArgs),
    /// Periodically probe live host hardware and atomically emit Kiln-compatible offer JSON.
    Serve(super::daemon::ComputeServeArgs),
    /// Strictly read-only live compute capacity and accelerator dashboard.
    Top(ComputeTopArgs),
}

/// Output wire format for `molten compute offers`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
#[octet::sealed_enum]
pub(crate) enum ComputeOffersFormat {
    /// Existing canonical Aspen offer + extended inventory output (100% backward compatible).
    #[default]
    Default,
    /// Kiln-compatible `molten.compute.offer.v1` GRES JSON projection.
    FleetGres,
}

/// CLI arguments for `molten compute offers`.
#[derive(Debug, clap::Args)]
pub(crate) struct ComputeOffersArgs {
    /// Emit structured JSON instead of human-readable output.
    #[arg(long)]
    pub(crate) json: bool,
    /// Offer projection format (`default` or `fleet-gres`).
    #[arg(long, value_enum, default_value = "default")]
    pub(crate) format: ComputeOffersFormat,
    /// Optional logical host identifier override.
    #[arg(long)]
    pub(crate) host_id: Option<String>,
    /// Optional authority identifier override.
    #[arg(long)]
    pub(crate) authority_id: Option<String>,
}

/// CLI arguments for `molten compute reserve`.
#[derive(Debug, clap::Args)]
pub(crate) struct ComputeReserveArgs {
    /// Advertised view ID to reserve (for example `view:tenstorrent-0` or `view:host-cpu-ram`).
    #[arg(long)]
    pub(crate) view: String,
    /// Pool claim in `POOL_ID=QUANTITY` format (repeatable).
    #[arg(long = "pool", required = true)]
    pub(crate) pools: Vec<String>,
    /// Consumer identity acquiring the reservation lease.
    #[arg(long, default_value = "operator-cli")]
    pub(crate) consumer: String,
    /// Optional explicit operation identifier.
    #[arg(long)]
    pub(crate) operation_id: Option<String>,
    /// Lease duration in seconds (bounded to `1..=86400`).
    #[arg(long, default_value_t = 60)]
    pub(crate) ttl_secs: u64,
    /// Optional node state directory for durable cross-invocation reservation enforcement.
    #[arg(long)]
    pub(crate) state_root: Option<std::path::PathBuf>,
    /// Optional cgroup v2 directory for symlink-safe isolation materialization.
    #[arg(long)]
    pub(crate) cgroup_root: Option<std::path::PathBuf>,
    /// Optional logical host identifier override.
    #[arg(long)]
    pub(crate) host_id: Option<String>,
    /// Emit structured JSON instead of human-readable output.
    #[arg(long)]
    pub(crate) json: bool,
}

/// CLI arguments for `molten compute exec`.
#[derive(Debug, clap::Args)]
pub(crate) struct ComputeExecArgs {
    /// Active reservation allocation identifier (`--lease <ALLOCATION_ID>`).
    #[arg(long)]
    pub(crate) lease: String,
    /// Node state directory containing `compute-reservations.json`.
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    /// Optional cgroup v2 root directory for symlink-safe child process enrollment.
    #[arg(long)]
    pub(crate) cgroup_root: Option<std::path::PathBuf>,
    /// Optional logical host identifier override.
    #[arg(long)]
    pub(crate) host_id: Option<String>,
    /// Emit structured JSON receipt to stdout instead of human-readable output.
    #[arg(long)]
    pub(crate) json: bool,
    /// Command and arguments to execute under lease isolation (`-- <cmd> [args...]`).
    #[arg(last = true, required = true)]
    pub(crate) command: Vec<String>,
}

/// CLI arguments for `molten compute release`.
#[derive(Debug, clap::Args)]
pub(crate) struct ComputeReleaseArgs {
    /// Active reservation allocation identifier (`--lease <ALLOCATION_ID>`).
    #[arg(long)]
    pub(crate) lease: String,
    /// Node state directory containing `compute-reservations.json`.
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    /// Optional cgroup v2 root directory for symlink-safe leaf teardown.
    #[arg(long)]
    pub(crate) cgroup_root: Option<std::path::PathBuf>,
    /// Optional logical host identifier override.
    #[arg(long)]
    pub(crate) host_id: Option<String>,
    /// Emit structured JSON receipt instead of human-readable output.
    #[arg(long)]
    pub(crate) json: bool,
}

/// CLI arguments for `molten compute top`.
#[derive(Debug, clap::Args)]
pub(crate) struct ComputeTopArgs {
    /// Optional node state directory to inspect strictly read-only.
    #[arg(long)]
    pub(crate) state_root: Option<std::path::PathBuf>,
    /// Optional logical host identifier override.
    #[arg(long)]
    pub(crate) host_id: Option<String>,
    /// Emit structured JSON instead of human-readable output.
    #[arg(long)]
    pub(crate) json: bool,
}

pub(super) struct FieldName<'a>(pub(super) &'a str);

pub(super) fn validate_identifier(value: &str, field: FieldName<'_>) -> molten::failures::Result<()> {
    let field = field.0;
    if value.is_empty()
        || value.len() > molten::compute_capacity::MAX_TEXT
        || value.bytes().any(|b| b.is_ascii_control())
    {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "invalid {field}: must be non-empty, <= {} bytes, and contain no control characters",
            molten::compute_capacity::MAX_TEXT
        )));
    }
    Ok(())
}
