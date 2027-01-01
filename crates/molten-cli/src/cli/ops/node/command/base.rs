#[derive(Debug, clap::Args)]
pub(crate) struct Init {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long, default_value = "node:local")]
    pub(crate) node_id: String,
    #[arg(long)]
    pub(crate) config_out: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) identity_receipt_out: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) profile_resolution_out: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) profile_ref: Option<String>,
    #[arg(long)]
    pub(crate) actual_profile_ref: Option<String>,
    #[arg(long, default_value = "checked-export")]
    pub(crate) profile_source_kind: String,
    #[arg(long, default_value = "pilot")]
    pub(crate) profile_tier: String,
    #[arg(long, default_value = molten::codec::PROD_OPS_DEPLOYMENT_PROFILE_SCHEMA)]
    pub(crate) profile_schema_id: String,
    #[arg(long, default_value = "1")]
    pub(crate) profile_schema_version: String,
    #[arg(long, default_value = "nickel")]
    pub(crate) profile_source_language: String,
    #[arg(long)]
    pub(crate) profile_identity: Option<String>,
    #[arg(long)]
    pub(crate) profile_state_root_ref: Option<String>,
    #[arg(long = "adapter-profile")]
    pub(crate) adapter_profiles: Vec<String>,
    #[arg(long = "policy-ref")]
    pub(crate) policy_refs: Vec<String>,
    #[arg(long = "capability-ref")]
    pub(crate) capability_refs: Vec<String>,
    #[arg(long = "resource-ref")]
    pub(crate) resource_refs: Vec<String>,
    #[arg(long = "effect-profile-ref")]
    pub(crate) effect_profile_refs: Vec<String>,
    #[arg(long = "overrideable-field")]
    pub(crate) overrideable_fields: Vec<String>,
    #[arg(long)]
    pub(crate) override_state_root_ref: Option<String>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Run {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) startup_out: Option<std::path::PathBuf>,
    /// How to treat a previous startup without a clean shutdown receipt. `classify` restarts only
    /// when state-root evidence shows no pending control work, open job or adapter with unknown
    /// effects, and asserts that no process of the previous run is still alive.
    #[arg(long, value_enum, default_value = "deny")]
    pub(crate) unclean_restart: UncleanRestart,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
#[octet::sealed_enum]
pub(crate) enum UncleanRestart {
    Deny,
    Classify,
}

#[derive(Debug, clap::Args)]
pub(crate) struct RunLoop {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    /// Opt in to an independently signed observation selection inside state-root.
    #[arg(long)]
    pub(crate) linux_observation_selection: Option<String>,
    #[arg(long, default_value_t = molten::daemon_core::DEFAULT_CONTROL_LOOP_REQUESTS)]
    pub(crate) max_requests: u64,
    #[arg(long)]
    pub(crate) receipt_out: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) heartbeat_out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Serve {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    /// Opt in to an independently signed observation selection inside state-root.
    #[arg(long)]
    pub(crate) linux_observation_selection: Option<String>,
    #[arg(long, default_value = molten::daemon_core::DEFAULT_CONTROL_INGRESS_TOPIC)]
    pub(crate) topic: String,
    #[arg(long, default_value_t = molten::daemon_core::DEFAULT_CONTROL_SERVICE_TICKS)]
    pub(crate) max_ticks: u64,
    /// Run continuously without `--max-ticks` exhaustion until graceful shutdown or
    /// `--stop-marker`.
    #[arg(long)]
    pub(crate) continuous: bool,
    /// Wait between idle ticks in milliseconds (1..=60000); a tick that did work does not wait.
    #[arg(
        long,
        default_value_t = molten::daemon_core::DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS,
        value_parser = clap::value_parser!(u64).range(1..=60_000)
    )]
    pub(crate) tick_interval_ms: u64,
    /// State-root-relative marker whose presence ends the run at the next tick boundary.
    #[arg(long)]
    pub(crate) stop_marker: Option<String>,
    #[arg(long, default_value_t = molten::daemon_core::DEFAULT_CONTROL_LOOP_REQUESTS)]
    pub(crate) max_requests_per_tick: u64,
    #[arg(long)]
    pub(crate) live_iroh: bool,
    /// Serve serial local service-host requests through the retained native owner.
    #[arg(long, requires = "live_iroh")]
    pub(crate) service_host_control_stdio: bool,
    #[arg(long, default_value_t = molten::daemon_core::DEFAULT_CONTROL_LIVE_LISTENER_EVENTS)]
    pub(crate) live_max_events: u64,
    #[arg(long, default_value_t = molten::daemon_core::DEFAULT_CONTROL_LIVE_LISTENER_TIMEOUT_MS)]
    pub(crate) live_event_timeout_ms: u64,
    /// Explicit routable `IP:PORT` for the live listener (for example a VM's LAN address); the
    /// default stays `127.0.0.1` with an ephemeral port. Wildcards and port 0 are refused.
    #[arg(long, requires = "live_iroh", value_parser = parse_live_bind)]
    pub(crate) live_bind: Option<std::net::SocketAddr>,
    #[arg(long)]
    pub(crate) service_receipt_out: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) live_ticket_out: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) supervisor_policy: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) receipt_out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Status {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) health_out: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) receipt_out: Option<std::path::PathBuf>,
    /// Canonical EACCES-before-open attempt evidence, written outside state_root.
    #[arg(long)]
    pub(crate) failure_receipt_out: Option<std::path::PathBuf>,
    /// Inspect `state_root` strictly read-only via `NodeStateView` without writing any files.
    #[arg(long)]
    pub(crate) read_only: bool,
}

/// Read the node's control deliveries, pending requests, and processed
/// requests without writing to the state root.
#[derive(Debug, clap::Args)]
pub(crate) struct History {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Stop {
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    #[arg(long)]
    pub(crate) shutdown_out: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) receipt_out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct Show {
    pub(crate) artifact: std::path::PathBuf,
}

/// Seal a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust` `vein_envelope`
/// signed with Ed25519.
#[derive(Debug, clap::Args)]
pub(crate) struct SealMantleTrust {
    /// Target host name bound into the signed trust payload.
    #[arg(long)]
    pub(crate) host: String,
    /// Path to the `molten` executable to seal (defaults to canonicalized `/proc/self/exe`).
    #[arg(long)]
    pub(crate) molten_bin: Option<std::path::PathBuf>,
    /// Path to the Fleet TCB CA directory containing `fleet-tcb-pins.json`.
    #[arg(long)]
    pub(crate) fleet_tcb_ca_dir: std::path::PathBuf,
    /// Path to the Ed25519 signing seed file (32 raw bytes or 64 hex characters).
    #[arg(long)]
    pub(crate) signing_key_file: std::path::PathBuf,
    /// Generate a fresh OS CSPRNG 32-byte Ed25519 seed with `0600` permissions if
    /// `--signing-key-file` does not exist.
    #[arg(long)]
    pub(crate) generate_key: bool,
    /// Destination path for the sealed trust artifact (written atomically). A `.json` path writes
    /// the daemon-compatible `source-gate-trust.json` + `$PREV_GEN` companion alongside a sibling
    /// `.v2.preserves` canonical Preserves v2 envelope; a `.preserves` path writes the canonical
    /// Preserves v2 envelope directly.
    #[arg(long)]
    pub(crate) out: std::path::PathBuf,
}

/// Verify a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust` envelope
/// against externally pinned TCB trust roots, or inspect a legacy JSON file in read-only
/// non-admitting `--legacy-audit` mode.
#[derive(Debug, clap::Args)]
pub(crate) struct VerifyMantleTrust {
    /// Path to the `source-gate-trust` file to verify or audit.
    #[arg(long)]
    pub(crate) trust: std::path::PathBuf,
    /// Strictly read-only, non-admitting audit mode for legacy JSON `source-gate-trust.json`
    /// files. Never produces an admission witness and always exits non-zero.
    #[arg(long)]
    pub(crate) legacy_audit: bool,
}

/// `--live-bind` parser: one explicit unicast `IP:PORT`, never a wildcard or port 0.
pub(crate) fn parse_live_bind(text: &str) -> Result<std::net::SocketAddr, String> {
    molten::daemon_core::parse_live_bind_address(text).map_err(|error| error.to_string())
}
