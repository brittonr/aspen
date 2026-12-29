//! Atomic disk persistence and symlink-safe KEK/file loading for the Aspen Vault Authority.
//!
//! Plaintext secrets and the Cluster KEK are NEVER written to `vault-catalog.json`.

mod catalog;
pub mod entropy;
mod files;
mod kek;

pub(crate) use catalog::VaultCatalogFile;
pub(crate) use catalog::append_audit_event_durable;
pub(crate) use catalog::decode_and_validate_catalog;
pub(crate) use catalog::load_state_machine_if_present;
pub(crate) use catalog::persist_catalog_atomic;
pub(crate) use catalog::persist_state_machine_atomic;
pub use entropy::DeterministicVaultRng;
pub use entropy::OsVaultRng;
pub use entropy::VaultRng;
pub use files::load_uki_policy_file;
pub use files::read_bounded_declarative_config_file;
#[cfg(test)]
pub(crate) use files::read_bounded_declarative_config_file_with_roots;
pub use files::read_bounded_regular_file;
pub use files::reject_immutable_store_path;
pub use kek::SplitKekSummary;
pub use kek::generate_envelope_entropy;
pub use kek::generate_envelope_entropy_with;
pub use kek::load_kek_file;
pub use kek::load_kek_from_shares;
pub use kek::load_kek_share_file;
pub use kek::write_kek_shares_dir;
pub use kek::write_shares_dir_with;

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
