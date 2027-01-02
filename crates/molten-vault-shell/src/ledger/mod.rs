//! Durable, thread-safe Vault Authority store backed by `molten-vault-core` (`CatalogStateMachine`
//! and `SecretCatalog`) with monotonic Raft `(term, log_index)` fencing and durable audit journal
//! persistence.

mod mutations;
mod queries;

pub use mutations::AuthorizeOpenRequest;
pub use mutations::SealForPutRequest;

/// Health snapshot reported by `GET /v1/secrets/health`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct AuthorityHealthSummary {
    pub secret_count: u64,
    pub revoked_machine_count: u64,
    pub audit_count: u64,
    pub rv: u64,
}

#[derive(Debug)]
struct StoreState {
    state_machine: molten_vault_core::CatalogStateMachine,
    stage_seq: u64,
}

/// Thread-safe, durable Aspen Vault Authority replicated state machine + in-memory Cluster KEK.
#[derive(Debug)]
pub struct SecretStore {
    file_path: std::path::PathBuf,
    state_path: std::path::PathBuf,
    audit_path: std::path::PathBuf,
    kek: molten_vault_core::ClusterKek,
    capability_key: molten_vault_core::CapabilityAuthorityKey,
    state: std::sync::Mutex<StoreState>,
}

impl SecretStore {
    /// Open or initialize a durable vault store in `state_dir`, loading the Cluster KEK strictly
    /// into memory from `kek_file`.
    ///
    /// # Errors
    /// Returns a diagnostic if the KEK file or existing catalog/state fails validation.
    pub fn open(state_dir: &std::path::Path, kek_file: &std::path::Path) -> core::result::Result<Self, String> {
        let kek = crate::persist::load_kek_file(kek_file)?;
        Self::open_with_kek(state_dir, kek)
    }

    /// Open or initialize a durable vault store in `state_dir`, reconstructing the Cluster KEK
    /// strictly in memory from a `k`-of-`n` quorum of Shamir share files.
    ///
    /// # Errors
    /// Returns a diagnostic if share loading, quorum/commitment verification, or existing catalog
    /// validation fails.
    pub fn open_with_kek_shares(
        state_dir: &std::path::Path,
        share_paths: &[std::path::PathBuf],
    ) -> core::result::Result<Self, String> {
        let kek = crate::persist::load_kek_from_shares(share_paths)?;
        Self::open_with_kek(state_dir, kek)
    }

    /// Open or initialize a durable vault store in `state_dir` with an explicit in-memory KEK.
    ///
    /// # Errors
    /// Returns a diagnostic if `state_dir` cannot be created or if existing state fails validation.
    pub fn open_with_kek(
        state_dir: &std::path::Path,
        kek: molten_vault_core::ClusterKek,
    ) -> core::result::Result<Self, String> {
        crate::persist::reject_immutable_store_path(state_dir, "vault state directory")?;
        if let Ok(meta) = std::fs::symlink_metadata(state_dir) {
            if meta.file_type().is_symlink() {
                return Err(format!("vault state directory {} must not be a symlink", state_dir.display()));
            }
            if !meta.file_type().is_dir() {
                return Err(format!("vault state directory {} must be a directory", state_dir.display()));
            }
        }
        std::fs::create_dir_all(state_dir)
            .map_err(|err| format!("cannot create vault state dir {}: {err}", state_dir.display()))?;
        let file_path = state_dir.join(crate::persist::VAULT_CATALOG_FILENAME);
        let state_path = state_dir.join(crate::persist::VAULT_STATE_FILENAME);
        let audit_path = state_dir.join(crate::persist::VAULT_AUDIT_LOG_FILENAME);
        let state_machine = crate::storage::inventory::load_state_machine_if_present(&state_path, &file_path)?;
        let capability_key = molten_vault_core::CapabilityAuthorityKey::derive_from_kek(&kek);
        debug_assert!(state_dir.is_dir());
        debug_assert_ne!(file_path, state_path);
        Ok(Self {
            file_path,
            state_path,
            audit_path,
            kek,
            capability_key,
            state: std::sync::Mutex::new(StoreState {
                state_machine,
                stage_seq: 0,
            }),
        })
    }

    /// Borrow the active in-memory Cluster KEK.
    #[must_use]
    pub const fn kek(&self) -> &molten_vault_core::ClusterKek {
        &self.kek
    }

    /// Borrow the derived capability-token authority key.
    #[must_use]
    pub const fn capability_key(&self) -> &molten_vault_core::CapabilityAuthorityKey {
        &self.capability_key
    }

    /// Path to the encrypted catalog file on disk.
    #[must_use]
    pub fn catalog_path(&self) -> &std::path::Path {
        &self.file_path
    }

    /// Path to the replicated Raft state machine snapshot file on disk.
    #[must_use]
    pub fn state_path(&self) -> &std::path::Path {
        &self.state_path
    }

    /// Path to the durable append-only JSONL audit journal on disk.
    #[must_use]
    pub fn audit_log_path(&self) -> &std::path::Path {
        &self.audit_path
    }

    fn persist_all(
        &self,
        state_machine: &molten_vault_core::CatalogStateMachine,
        seq: u64,
    ) -> core::result::Result<(), String> {
        crate::storage::inventory::persist_catalog_atomic(&self.file_path, state_machine.catalog(), seq)?;
        crate::storage::inventory::persist_state_machine_atomic(&self.state_path, state_machine, seq)?;
        if let Some(latest_event) = state_machine.catalog().audit_log(1).into_iter().last() {
            crate::storage::inventory::append_audit_event_durable(&self.audit_path, &latest_event)?;
        }
        Ok(())
    }
}
