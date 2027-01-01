#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]
#![register_tool(tigerstyle)]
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
#[path = "break_glass/mod.rs"]
mod emergency;
mod handler;
mod ledger;
mod listener;
mod meshlink;
pub mod persist {
    pub use crate::storage::*;
}
mod requester;
mod storage;
#[cfg(unix)]
mod uds;

#[cfg(test)]
mod tests;

pub use emergency::BREAK_GLASS_AUDIT_LOG_FILENAME;
pub use emergency::LOCAL_RECOVERY_ANCHOR_FILENAME;
pub use emergency::LocalBreakGlassRunner;
pub use emergency::LocalHardwareKeyRecoveryInput;
pub use emergency::LocalOfflineShareRecoveryInput;
pub use handler::SecretAuthorityService;
pub use handler::SecretFetchRequest;
pub use handler::SecretWriteMode;
pub use ledger::AuthorityHealthSummary;
pub use ledger::SecretStore;
pub use listener::AuthorityHttpServer;
pub use listener::MEASURED_UKI_HEADER;
pub use meshlink::ALPN_ONIX_SECRETS_V1;
pub use meshlink::AuthorityIrohClient;
pub use meshlink::AuthorityIrohServer;
pub use meshlink::load_iroh_secret_key;
pub use requester::AuthorityClientReply;
pub use requester::AuthorityHttpClient;
pub use storage::DeterministicSecretRng;
pub use storage::OsSecretRng;
pub use storage::SplitKekSummary;
pub use storage::VAULT_AUDIT_LOG_FILENAME;
pub use storage::VAULT_CATALOG_FILENAME;
pub use storage::VAULT_CATALOG_SCHEMA;
pub use storage::VAULT_STATE_FILENAME;
pub use storage::VaultRng;
pub use storage::generate_envelope_entropy;
pub use storage::generate_envelope_entropy_with;
pub use storage::load_kek_file;
pub use storage::load_kek_from_shares;
pub use storage::load_kek_share_file;
pub use storage::load_uki_policy_file;
pub use storage::read_bounded_declarative_config_file;
pub use storage::read_bounded_regular_file;
pub use storage::reject_immutable_store_path;
pub use storage::write_kek_shares_dir;
pub use storage::write_shares_dir_with;
#[cfg(unix)]
pub use uds::AuthorityUnixServer;
#[cfg(unix)]
pub use uds::PeerCredential;
#[cfg(unix)]
pub use uds::PeerCredentialPolicy;
#[cfg(unix)]
pub use uds::UNIX_SOCKET_MODE;
#[cfg(unix)]
pub use uds::send_unix_http_request;
#[cfg(unix)]
pub use uds::validate_symlink_safe_socket_path;

/// Default HTTP server URL used by `molten vault` CLI subcommands.
pub const DEFAULT_VAULT_SERVER_URL: &str = "http://127.0.0.1:8443";
const MAX_PEER_MAP_BYTES: u64 = 1_048_576;

/// Structured HTTP/Iroh JSON response produced by [`SecretAuthorityService`].
#[derive(Clone)]
#[derive(Debug)]
pub struct AuthorityResponse {
    pub status: u16,
    pub body: serde_json::Value,
}

impl AuthorityResponse {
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
pub struct AuthorityPeerMap {
    peers: std::collections::BTreeMap<::iroh::EndpointId, String>,
}

impl Default for AuthorityPeerMap {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthorityPeerMap {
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

    /// Load a peer map JSON file (accepts either `{ "<endpoint_id>": "<machine>" }` or
    /// `{ "peers": { "<endpoint_id>": "<machine>" } }`), refusing symlinks outside
    /// `/mantle/store/` and `/nix/store/`.
    ///
    /// # Errors
    /// Returns a diagnostic if reading, parsing, or validating any endpoint ID or machine slug
    /// fails.
    pub fn load_json_file(path: &std::path::Path) -> core::result::Result<Self, String> {
        let raw = persist::read_bounded_declarative_config_file(path, MAX_PEER_MAP_BYTES)?;
        Self::parse_json_bytes(path, &raw)
    }

    #[cfg(test)]
    pub(crate) fn load_json_file_with_roots(
        path: &std::path::Path,
        allowed_roots: &[&str],
    ) -> core::result::Result<Self, String> {
        let raw =
            storage::files::read_bounded_declarative_config_file_with_roots(path, MAX_PEER_MAP_BYTES, allowed_roots)?;
        Self::parse_json_bytes(path, &raw)
    }

    fn parse_json_bytes(path: &std::path::Path, raw: &[u8]) -> core::result::Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_slice(raw).map_err(|err| format!("peer map {} is invalid JSON: {err}", path.display()))?;
        let obj = value.as_object().ok_or_else(|| format!("peer map {} must be a JSON object", path.display()))?;
        let table = match obj.get("peers") {
            Some(inner) => inner
                .as_object()
                .ok_or_else(|| format!("peer map {} field `peers` must be a JSON object", path.display()))?,
            None => obj,
        };
        let mut map = Self::new();
        for (raw_id, raw_machine) in table {
            map.insert_json_entry(raw_id, raw_machine)?;
        }
        Ok(map)
    }

    fn insert_json_entry(&mut self, raw_id: &str, raw_machine: &serde_json::Value) -> core::result::Result<(), String> {
        let endpoint_id = raw_id
            .parse::<::iroh::EndpointId>()
            .map_err(|err| format!("invalid Iroh endpoint id `{raw_id}` in peer map: {err}"))?;
        let machine = raw_machine
            .as_str()
            .ok_or_else(|| format!("peer map entry for `{raw_id}` must be a string machine name"))?;
        self.insert(endpoint_id, machine.to_owned())
    }
}

/// Explicit injected timestamp port for [`SecretAuthorityService`] (eliminates ambient wall-clock
/// reads from request handlers and tests).
pub trait VaultClock: Send + Sync + std::fmt::Debug {
    /// Return the current authority-injected or logical timestamp in milliseconds.
    fn now_ms(&self) -> u64;
}

/// Single live OS wall-clock adapter for `aspen-vault` / `molten vault serve`.
///
/// Fails closed to `u64::MAX` if the host clock predates `UNIX_EPOCH` or overflows `u64`
/// milliseconds so capability token expiry checks (`now_ms >= claims.expires_ms`) can never fail
/// open.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemAuthorityClock;

impl VaultClock for SystemAuthorityClock {
    #[allow(
        tigerstyle::ambient_clock,
        reason = "SystemVaultClock is the single live OS wall-clock adapter for aspen-vault; core token validation receives injected now_ms"
    )]
    fn now_ms(&self) -> u64 {
        match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(dur) => dur.as_secs().saturating_mul(1_000).saturating_add(u64::from(dur.subsec_millis())),
            Err(_) => u64::MAX,
        }
    }
}

/// Deterministic monotonic logical clock for tests and simulations (zero ambient clock reads).
#[derive(Debug)]
pub struct MonotonicAuthorityClock {
    next_ms: std::sync::atomic::AtomicU64,
}

impl MonotonicAuthorityClock {
    /// Construct a monotonic logical clock starting at `initial_ms`.
    #[must_use]
    pub const fn new(initial_ms: u64) -> Self {
        Self {
            next_ms: std::sync::atomic::AtomicU64::new(initial_ms),
        }
    }

    /// Peek the next timestamp without advancing the counter.
    #[must_use]
    pub fn current_ms(&self) -> u64 {
        self.next_ms.load(std::sync::atomic::Ordering::Acquire)
    }
}

impl Default for MonotonicAuthorityClock {
    fn default() -> Self {
        Self::new(1)
    }
}

impl VaultClock for MonotonicAuthorityClock {
    fn now_ms(&self) -> u64 {
        self.next_ms.fetch_add(1, std::sync::atomic::Ordering::AcqRel)
    }
}
