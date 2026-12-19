#![forbid(unsafe_code)]
//! Native Aspen Vault Authority runtime: durable envelope-encrypted catalog store, wire-compatible
//! HTTP `/v1/secrets/*` server & client (`hyper`), and direct-LAN Iroh ALPN `/onix/secrets/1`.
//!
//! Security invariants:
//! - Plaintext is sealed in memory with the Cluster KEK BEFORE any disk write; ZERO plaintext bytes
//!   ever touch `--state-dir`.
//! - `POST /v1/secrets/fetch` uses `#[serde(deny_unknown_fields)]` and accepts `{id, unit, machine,
//!   capability_token?}` for full backwards compatibility with `onix-creds-agent`.
//! - On Iroh ALPN `/onix/secrets/1`, peer Ed25519 `EndpointId` is verified against the configured
//!   peer map; any machine-identity mismatch fails closed with `403 secret_machine_spoof`.

pub mod cli;
pub mod client;
pub mod http;
pub mod iroh;
pub mod persist;
pub mod replication;
pub mod service;
pub mod store;

#[cfg(test)]
mod tests;

pub use client::VaultClientReply;
pub use client::VaultHttpClient;
pub use http::MEASURED_UKI_HEADER;
pub use http::VaultHttpServer;
pub use iroh::ALPN_ONIX_SECRETS_V1;
pub use iroh::ALPN_ONIX_VAULT_V1;
pub use iroh::VaultIrohClient;
pub use iroh::VaultIrohRpcRequest;
pub use iroh::VaultIrohServer;
pub use iroh::load_iroh_secret_key;
pub use persist::SplitKekSummary;
pub use persist::VAULT_CATALOG_FILENAME;
pub use persist::VAULT_CATALOG_SCHEMA;
pub use persist::VAULT_REPLICATION_FILENAME;
pub use persist::VaultReplicationPolicyFile;
pub use persist::VaultReplicationPolicyPeer;
pub use persist::generate_envelope_entropy;
pub use persist::generate_rotated_secret_plaintext;
pub use persist::load_kek_file;
pub use persist::load_kek_from_shares;
pub use persist::load_kek_share_file;
pub use persist::load_replication_policy_file;
pub use persist::load_uki_policy_file;
pub use persist::read_bounded_regular_file;
pub use persist::write_kek_shares_dir;
pub use replication::BOOT_ATTESTATION_SCHEMA;
pub use replication::CatchUpReport;
pub use replication::QuorumReplicationReport;
pub use replication::SignedBootAttestation;
pub use replication::UnsealFromPeersInput;
pub use replication::UnsealPeerConfig;
pub use replication::UnsealShareReply;
pub use replication::UnsealShareRequest;
pub use replication::UnsealedPeerKek;
pub use replication::VaultPeerEndpoint;
pub use replication::VaultSyncRequest;
pub use replication::catch_up_store_from_peers;
pub use replication::load_boot_attestation_file;
pub use replication::replicate_entry_to_peers;
pub use replication::sign_boot_attestation;
pub use replication::unseal_kek_from_peers;
pub use replication::verify_boot_attestation;
pub use replication::verify_delta_ed25519_signatures;
pub use replication::verify_ed25519_signature_hex;
pub use replication::verify_entry_ed25519_signature;
pub use replication::verify_snapshot_ed25519_signature;
pub use service::VaultAuthorityService;
pub use service::VaultFetchRequest;
pub use store::VaultHealthSummary;
pub use store::VaultReplicationStatus;
pub use store::VaultStore;

/// Default HTTP server URL used by `molten vault` CLI subcommands.
pub const DEFAULT_VAULT_SERVER_URL: &str = "http://127.0.0.1:8443";
const MAX_PEER_MAP_BYTES: u64 = 1_048_576;

/// Structured HTTP/Iroh JSON response produced by [`VaultAuthorityService`].
#[derive(Clone)]
#[derive(Debug)]
pub struct VaultResponse {
    pub status: u16,
    pub body: serde_json::Value,
}

impl VaultResponse {
    #[must_use]
    pub const fn ok(body: serde_json::Value) -> Self {
        Self { status: 200, body }
    }

    #[must_use]
    pub fn error(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self {
            status,
            body: serde_json::json!({
                "error": {
                    "code": code,
                    "message": message.into(),
                }
            }),
        }
    }

    #[must_use]
    pub fn from_secret_error(err: &molten_vault_core::SecretError) -> Self {
        Self::error(err.http_status(), err.code(), err.to_string())
    }
}

/// Mapping from authenticated Iroh Ed25519 `EndpointId` to logical Aspen machine slug.
#[derive(Clone)]
#[derive(Debug)]
pub struct VaultPeerMap {
    peers: std::collections::BTreeMap<::iroh::EndpointId, String>,
}

impl Default for VaultPeerMap {
    fn default() -> Self {
        Self::new()
    }
}

impl VaultPeerMap {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            peers: std::collections::BTreeMap::new(),
        }
    }

    /// Insert one authenticated `(endpoint_id, machine)` mapping.
    ///
    /// # Errors
    /// Returns a diagnostic if `machine` is not a valid slug.
    pub fn insert(&mut self, endpoint_id: ::iroh::EndpointId, machine: String) -> core::result::Result<(), String> {
        molten_vault_core::validate_slug("peer_map.machine", &machine)
            .map_err(|err| format!("invalid peer-map machine `{machine}`: {err}"))?;
        self.peers.insert(endpoint_id, machine);
        Ok(())
    }

    /// Resolve a verified Iroh `EndpointId` to its configured machine slug.
    #[must_use]
    pub fn machine_for(&self, endpoint_id: &::iroh::EndpointId) -> Option<&str> {
        self.peers.get(endpoint_id).map(String::as_str)
    }

    /// Number of enrolled peers.
    #[must_use]
    pub fn peer_count(&self) -> u64 {
        self.peers.len() as u64
    }

    /// True if no peers are enrolled.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.peers.is_empty()
    }

    /// Return the sorted set of enrolled machine slugs in this peer map.
    #[must_use]
    pub fn machines(&self) -> std::collections::BTreeSet<String> {
        self.peers.values().cloned().collect()
    }

    /// Load a peer map JSON file (accepts either `{ "<endpoint_id>": "<machine>" }` or
    /// `{ "peers": { "<endpoint_id>": "<machine>" } }`), refusing symlinks outside `/nix/store/`.
    ///
    /// # Errors
    /// Returns a diagnostic if reading, parsing, or validating any endpoint ID or machine slug
    /// fails.
    pub fn load_json_file(path: &std::path::Path) -> core::result::Result<Self, String> {
        let raw = persist::read_bounded_declarative_config_file(path, MAX_PEER_MAP_BYTES)?;
        let value: serde_json::Value = serde_json::from_slice(&raw)
            .map_err(|err| format!("peer map {} is invalid JSON: {err}", path.display()))?;
        let obj = value.as_object().ok_or_else(|| format!("peer map {} must be a JSON object", path.display()))?;
        let table = match obj.get("peers") {
            Some(inner) => inner
                .as_object()
                .ok_or_else(|| format!("peer map {} field `peers` must be a JSON object", path.display()))?,
            None => obj,
        };
        let mut map = Self::new();
        for (raw_id, raw_machine) in table {
            let endpoint_id = raw_id
                .parse::<::iroh::EndpointId>()
                .map_err(|err| format!("invalid Iroh endpoint id `{raw_id}` in peer map: {err}"))?;
            let machine = raw_machine
                .as_str()
                .ok_or_else(|| format!("peer map entry for `{raw_id}` must be a string machine name"))?;
            map.insert(endpoint_id, machine.to_owned())?;
        }
        Ok(map)
    }
}

/// Current wall-clock timestamp in Unix milliseconds (saturating at `0` before epoch).
#[must_use]
pub fn now_unix_ms() -> u64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(dur) => u64::try_from(dur.as_millis()).map_or(u64::MAX, |ms| ms),
        Err(_) => 0,
    }
}
