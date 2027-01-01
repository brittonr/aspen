//! Atomic disk persistence and symlink-safe KEK/file loading for the Aspen Vault Authority.
//!
//! Plaintext secrets and the Cluster KEK are NEVER written to `vault-catalog.json`.

pub mod entropy;
pub(crate) mod files;
pub(crate) mod inventory;
mod keyring;

pub use entropy::*;
pub use files::*;
pub use keyring::*;

/// Schema identifier stored in `vault-catalog.json`.
pub const VAULT_CATALOG_SCHEMA: &str = "aspen.vault-catalog.v1";
/// Default filename for the encrypted catalog inside `--state-dir`.
pub const VAULT_CATALOG_FILENAME: &str = "vault-catalog.json";
/// Default filename for the replicated Raft state machine snapshot inside `--state-dir`.
pub const VAULT_STATE_FILENAME: &str = "vault-state.json";
/// Default filename for the durable append-only JSONL audit journal inside `--state-dir`.
pub const VAULT_AUDIT_LOG_FILENAME: &str = "vault-audit.jsonl";
/// Maximum serialized byte size of `vault-catalog.json` / replicated snapshot (16 MiB).
pub const MAX_VAULT_CATALOG_BYTES: u64 = 16 * 1024 * 1024;
