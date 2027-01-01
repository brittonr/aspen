//! Clap command definitions for the standalone `aspen-vault` binary.

/// Top-level CLI arguments for `aspen-vault`.
#[derive(Debug)]
#[derive(clap::Parser)]
#[command(
    name = "aspen-vault",
    about = "Minimal-TCB native Aspen Vault Authority server and operator CLI"
)]
pub struct RootArgs {
    #[command(subcommand)]
    pub command: AuthoritySubcommand,
}

/// Supported `aspen-vault` subcommands (wire- and flag-identical to `molten vault`).
#[derive(Debug)]
#[derive(clap::Subcommand)]
#[octet::sealed_enum]
pub enum AuthoritySubcommand {
    /// Start the native Aspen Vault Authority HTTP + optional Iroh (`/onix/secrets/1`) server.
    Serve {
        /// HTTP listen socket address (e.g. `127.0.0.1:8443`).
        #[arg(long)]
        listen: std::net::SocketAddr,
        /// Path to the 32-byte raw or 64-char lowercase hex Cluster KEK file (kept in memory only).
        #[arg(
            long = "kek-file",
            conflicts_with = "kek_shares",
            required_unless_present = "kek_shares"
        )]
        kek_file: Option<std::path::PathBuf>,
        /// Comma-separated paths to a `k`-of-`n` quorum of Shamir KEK share JSON files (unsealed
        /// in memory with zero single-file KEK on disk).
        #[arg(
            long = "kek-shares",
            value_delimiter = ',',
            conflicts_with = "kek_file",
            required_unless_present = "kek_file"
        )]
        kek_shares: Option<Vec<std::path::PathBuf>>,
        /// Durable directory storing encrypted envelopes, ACLs, revocations, and audit log.
        #[arg(long = "state-dir")]
        state_dir: std::path::PathBuf,
        /// Optional JSON file enforcing approved measured UKI BLAKE3 boot hashes per machine.
        #[arg(long = "uki-policy")]
        uki_policy: Option<std::path::PathBuf>,
        /// Optional path to a 32-byte raw or 64-char hex Ed25519 Iroh secret key.
        #[arg(long = "iroh-key-file")]
        iroh_key_file: Option<std::path::PathBuf>,
        /// Optional JSON file mapping Iroh Ed25519 EndpointIds to logical machine names.
        #[arg(long = "peer-map")]
        peer_map: Option<std::path::PathBuf>,
        /// Optional explicit UDP bind address for the Iroh `/onix/secrets/1` endpoint.
        #[arg(long = "iroh-listen")]
        iroh_listen: Option<std::net::SocketAddr>,
        /// Optional `AF_UNIX` socket path (`0660`, symlink-safe) authenticating peers via
        /// `SO_PEERCRED`.
        #[arg(long = "unix-socket")]
        unix_socket_path: Option<std::path::PathBuf>,
        /// Optional JSON allowlist mapping Unix UIDs to vault principals for `--unix-socket`.
        #[arg(long = "unix-peer-allowlist")]
        unix_peer_allowlist: Option<std::path::PathBuf>,
    },
    /// Split a 32-byte Cluster KEK into `k`-of-`n` Shamir GF(256) `0600` JSON share files.
    SplitKek {
        /// Path to the 32-byte raw or 64-char lowercase hex Cluster KEK file to split.
        #[arg(long = "kek-file")]
        kek_file: std::path::PathBuf,
        /// Quorum threshold `k` (`2 <= k <= shares`).
        #[arg(long = "threshold")]
        threshold: u8,
        /// Total number of shares `n` (`threshold <= n <= 255`).
        #[arg(long = "shares")]
        shares: u8,
        /// Output directory where `share-1.json`..`share-<n>.json` (`0600`) will be written.
        #[arg(long = "out-dir")]
        out_dir: std::path::PathBuf,
    },
    /// Create a secret (or update/rotate with explicit ACL) from a file or `/dev/stdin`.
    Put {
        /// Canonical secret ID (`shared/<artifact>/<file>` or `machine:<host>/<artifact>/<file>`).
        #[arg(long)]
        id: String,
        /// Path to plaintext file or `/dev/stdin` (or `-`).
        #[arg(long)]
        file: std::path::PathBuf,
        /// Allowed machine slug (repeatable; required for `shared/*` secrets).
        #[arg(long = "machine")]
        machines: Vec<String>,
        /// Allowed systemd/workload unit name (repeatable; at least one required).
        #[arg(long = "unit")]
        units: Vec<String>,
        /// Allow clients to cache the leased secret offline for up to `max-lease-secs`.
        #[arg(long = "allow-offline-cache")]
        allow_offline_cache: bool,
        /// Maximum lease duration in seconds (default: 3600).
        #[arg(long = "max-lease-secs")]
        max_lease_secs: Option<u64>,
        /// Vault HTTP server URL.
        #[arg(long, default_value = crate::DEFAULT_VAULT_SERVER_URL)]
        server: String,
    },
    /// List stored secret metadata and revoked machines (never prints ciphertexts or plaintext).
    List {
        /// Vault HTTP server URL.
        #[arg(long, default_value = crate::DEFAULT_VAULT_SERVER_URL)]
        server: String,
        /// Emit raw JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Rotate an existing secret to the next monotonic version (`v -> v + 1`).
    Rotate {
        /// Canonical secret ID to rotate.
        #[arg(long)]
        id: String,
        /// Path to new plaintext file or `/dev/stdin` (or `-`).
        #[arg(long)]
        file: std::path::PathBuf,
        /// Vault HTTP server URL.
        #[arg(long, default_value = crate::DEFAULT_VAULT_SERVER_URL)]
        server: String,
    },
    /// Immediately revoke a machine so all subsequent secret fetches are denied.
    RevokeMachine {
        /// Logical machine slug to revoke.
        #[arg(long)]
        machine: String,
        /// Human-readable reason for revocation.
        #[arg(long)]
        reason: Option<String>,
        /// Vault HTTP server URL.
        #[arg(long, default_value = crate::DEFAULT_VAULT_SERVER_URL)]
        server: String,
    },
    /// Restore a previously revoked machine.
    RestoreMachine {
        /// Logical machine slug to restore.
        #[arg(long)]
        machine: String,
        /// Vault HTTP server URL.
        #[arg(long, default_value = crate::DEFAULT_VAULT_SERVER_URL)]
        server: String,
    },
    /// Print recent audit events from the Vault Authority ring buffer.
    Audit {
        /// Maximum number of recent events to fetch (1..=4096).
        #[arg(long)]
        limit: Option<u64>,
        /// Vault HTTP server URL.
        #[arg(long, default_value = crate::DEFAULT_VAULT_SERVER_URL)]
        server: String,
        /// Emit raw JSON output.
        #[arg(long)]
        json: bool,
    },
}
