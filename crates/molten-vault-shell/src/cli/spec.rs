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
    pub command: VaultSubcommand,
}

/// Arguments for `aspen-vault serve`.
#[derive(Debug)]
#[derive(clap::Args)]
#[command(group(clap::ArgGroup::new("kek_source").required(true).multiple(false)))]
pub struct ServeOptions {
    /// HTTP listen socket address (e.g. `127.0.0.1:8443`).
    #[arg(long)]
    pub listen: std::net::SocketAddr,
    /// Path to the 32-byte raw or 64-char lowercase hex Cluster KEK file (kept in memory only).
    #[arg(long = "kek-file", group = "kek_source")]
    pub kek_file: Option<std::path::PathBuf>,
    /// Comma-separated paths to a `k`-of-`n` quorum of Shamir KEK share JSON files (unsealed
    /// in memory with zero single-file KEK on disk).
    #[arg(long = "kek-shares", value_delimiter = ',', group = "kek_source")]
    pub kek_shares: Option<Vec<std::path::PathBuf>>,
    /// Autonomous peer-fetched Shamir quorum threshold `k` (`>= 2`): fetches `k - 1`
    /// authenticated peer shares to reconstruct the Cluster KEK strictly in zeroized RAM.
    #[arg(long = "kek-peer-quorum", group = "kek_source", requires = "local_kek_share")]
    pub kek_peer_quorum: Option<u8>,
    /// Path to this node's single local `0600` Shamir KEK share JSON file (used for peer
    /// unseal assembly and serving `/v1/vault/unseal-share` to allowlisted peers).
    #[arg(long = "local-kek-share")]
    pub local_kek_share: Option<std::path::PathBuf>,
    /// Durable directory storing encrypted envelopes, ACLs, revocations, and audit log.
    #[arg(long = "state-dir")]
    pub state_dir: std::path::PathBuf,
    /// Optional JSON file enforcing approved measured UKI BLAKE3 boot hashes per machine.
    #[arg(long = "uki-policy")]
    pub uki_policy: Option<std::path::PathBuf>,
    /// Optional path to a 32-byte raw or 64-char hex Ed25519 Iroh secret key.
    #[arg(long = "iroh-key-file")]
    pub iroh_key_file: Option<std::path::PathBuf>,
    /// Optional JSON file mapping Iroh Ed25519 EndpointIds to logical machine names.
    #[arg(long = "peer-map")]
    pub peer_map: Option<std::path::PathBuf>,
    /// Optional explicit UDP bind address for the Iroh `/onix/secrets/1` & `/onix/vault/1`
    /// endpoint.
    #[arg(long = "iroh-listen")]
    pub iroh_listen: Option<std::net::SocketAddr>,
    /// Optional logical replica node slug (defaults to `local-vault` or replication policy
    /// `node_id`).
    #[arg(long = "node-id")]
    pub node_id: Option<String>,
    /// Optional peer endpoints (`http://...` or `iroh://<eid>@<ip>:<port>`, optionally
    /// prefixed `<machine>=...`) used for autonomous peer unseal and catch-up sync.
    #[arg(long = "replication-peer", value_delimiter = ',')]
    pub replication_peers: Vec<String>,
    /// Optional JSON replication policy file (`aspen.vault-replication-policy.v1`).
    #[arg(long = "replication-policy")]
    pub replication_policy: Option<std::path::PathBuf>,
    /// Optional JSON file containing an Ed25519-signed `SignedBootAttestation` presented when
    /// requesting peer Shamir unseal shares over Iroh `/onix/vault/1`.
    #[arg(long = "boot-attestation-file")]
    pub boot_attestation_file: Option<std::path::PathBuf>,
    /// Optional pinned 64-hex Ed25519 boot-attestation authority public key used to verify peers'
    /// `SignedBootAttestation` receipts when UKI or generation policy is active.
    #[arg(long = "boot-attestation-pubkey")]
    pub boot_attestation_pubkey: Option<String>,
    /// Optional minimum boot generation required (via verified `SignedBootAttestation`) from peers
    /// requesting Shamir unseal shares.
    #[arg(long = "min-generation")]
    pub min_generation: Option<u64>,
}

/// Supported `aspen-vault` subcommands (wire- and flag-identical to `molten vault`).
#[derive(Debug)]
#[derive(clap::Subcommand)]
pub enum VaultSubcommand {
    /// Start the native Aspen Vault Authority HTTP + optional Iroh (`/onix/secrets/1`,
    /// `/onix/vault/1`) server.
    Serve(Box<ServeOptions>),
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
    /// Issue a deterministic, clock-injected ephemeral lease scoped to `(id, machine, unit)`.
    LeaseIssue {
        /// Canonical secret ID (`shared/<artifact>/<file>` or `machine:<host>/<artifact>/<file>`).
        #[arg(long)]
        id: String,
        /// Logical machine slug receiving the lease.
        #[arg(long)]
        machine: String,
        /// Systemd/workload unit name receiving the lease.
        #[arg(long)]
        unit: String,
        /// Optional requested lease TTL in seconds (capped by secret ACL `max_lease_secs`).
        #[arg(long = "ttl-secs")]
        ttl_secs: Option<u64>,
        /// Vault HTTP server URL.
        #[arg(long, default_value = crate::DEFAULT_VAULT_SERVER_URL)]
        server: String,
        /// Emit raw JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Deterministically rotate all secrets whose age meets or exceeds their rotation policy
    /// (`v -> v + 1`).
    RotateDue {
        /// Optional age threshold override in seconds (defaults to each secret's
        /// `acl.max_lease_secs`).
        #[arg(long = "max-age-secs")]
        max_age_secs: Option<u64>,
        /// Re-seal existing plaintext under a fresh DEK at `v -> v + 1` instead of generating new
        /// secret bytes.
        #[arg(long = "rekey-only")]
        rekey_only: bool,
        /// Report due secrets without mutating the catalog.
        #[arg(long = "dry-run")]
        dry_run: bool,
        /// Vault HTTP server URL.
        #[arg(long, default_value = crate::DEFAULT_VAULT_SERVER_URL)]
        server: String,
        /// Emit raw JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Immediately revoke a machine so all subsequent secret fetches and active leases are denied.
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
