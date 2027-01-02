//! Host-side Continuity GC-root hold manifest coordination & authority-gated release backed by
//! `cap-std` capability-rooted storage and `molten-retention-core::continuity_holds`.
//!
//! Wires directly to `molten_retention_core::continuity_holds::VerifiedRetentionAuthorityWitness`
//! (minted strictly via `admit_hold_authority` + `RetentionAuthorityVerifierPort`) — zero
//! duplicate witness types and zero raw caller-asserted authority booleans.
// r[impl molten.world_commit.continuity_snapshot_retention]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]

use std::io::Write as _;

use cap_fs_ext::OpenOptionsFollowExt as _;
pub use molten_retention_core::continuity_holds::VerifiedRetentionAuthorityWitness;

/// Filename of the canonical packed Preserves Mantle CAS GC-root manifest inside the coordinator
/// directory.
pub const CONTINUITY_GC_ROOT_MANIFEST_FILENAME: &str = "mantle-cas-gc-root-manifest.preserves";

/// Typed fail-closed errors for host Continuity GC-root hold coordination.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GcHoldError {
    MissingAuthorityWitness,
    RegistrationRejected(String),
    ReleaseDenied {
        reason: String,
        receipt: Box<molten_retention_core::continuity_holds::GcRootReleaseReceipt>,
    },
    PersistenceFailed(String),
    ExpiryFailed(String),
}

impl core::fmt::Display for GcHoldError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingAuthorityWitness => {
                f.write_str("continuity GC-root operation requires a verified retention authority witness")
            }
            Self::RegistrationRejected(msg) => write!(f, "continuity snapshot hold registration denied: {msg}"),
            Self::ReleaseDenied { reason, .. } => write!(f, "continuity snapshot hold release denied: {reason}"),
            Self::PersistenceFailed(msg) => write!(f, "GC-root manifest persistence failed: {msg}"),
            Self::ExpiryFailed(msg) => write!(f, "continuity snapshot hold expiry failed: {msg}"),
        }
    }
}

impl core::error::Error for GcHoldError {}

/// Host request to pin a Continuity/Workspace or forensic `WorldCommit` closure in Mantle CAS GC
/// roots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotHoldInput {
    pub hold_name: String,
    pub commit_ref: molten_preserves_core::identity::ContentRef,
    pub prolly_root_ref: molten_preserves_core::identity::ContentRef,
    pub prolly_subtree_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub mantle_blob_refs: Vec<molten_retention_core::continuity_holds::MantleCasBlobRef>,
    pub retention_class: String,
    pub owner_ref: molten_preserves_core::identity::ContentRef,
    pub policy_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub expires_at_tick: u64,
}

/// Capability-rooted host coordinator managing Continuity GC-root manifests (`onixos-gc.timer`)
/// over `cap-std` storage and [`ContinuityHoldLedger`].
// r[impl molten.world_commit.continuity_snapshot_retention]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]
#[derive(Debug)]
pub struct ContinuityGcRootCoordinator {
    state_dir: Option<cap_std::fs::Dir>,
    ledger: molten_retention_core::continuity_holds::ContinuityHoldLedger,
}

impl ContinuityGcRootCoordinator {
    /// Create a host GC-root coordinator persisting canonical packed Preserves manifests atomically
    /// inside `state_dir`.
    #[must_use]
    pub fn with_cap_dir(state_dir: cap_std::fs::Dir) -> Self {
        Self {
            state_dir: Some(state_dir),
            ledger: molten_retention_core::continuity_holds::ContinuityHoldLedger::new(),
        }
    }

    /// Create an in-memory host GC-root coordinator (for pure deterministic replay & tests).
    #[must_use]
    pub fn in_memory() -> Self {
        Self {
            state_dir: None,
            ledger: molten_retention_core::continuity_holds::ContinuityHoldLedger::new(),
        }
    }

    #[must_use]
    pub const fn ledger(&self) -> &molten_retention_core::continuity_holds::ContinuityHoldLedger {
        &self.ledger
    }

    #[must_use]
    pub fn current_manifest(&self) -> molten_retention_core::continuity_holds::GcRootManifest {
        self.ledger.gc_root_manifest()
    }

    /// Register a named Continuity/forensic snapshot hold using a canonical
    /// `molten-retention-core` [`VerifiedRetentionAuthorityWitness`], persisting the updated
    /// canonical GC-root manifest atomically.
    ///
    /// # Errors
    /// Returns [`GcHoldError`] fail-closed if authority is missing/expired, closure refs are
    /// invalid/empty, or manifest persistence fails.
    // r[impl molten.world_commit.continuity_snapshot_retention]
    // r[impl molten.world_commit.mantle_cas_gc_root_coordination]
    pub fn register_hold(
        &mut self,
        authority: Option<VerifiedRetentionAuthorityWitness>,
        input: &SnapshotHoldInput,
        now_tick: u64,
    ) -> Result<molten_retention_core::continuity_holds::GcRootRegistrationReceipt, GcHoldError> {
        let witness = authority.ok_or(GcHoldError::MissingAuthorityWitness)?;
        let req = molten_retention_core::continuity_holds::ContinuitySnapshotHoldRequest {
            hold_name: input.hold_name.clone(),
            commit_ref: input.commit_ref.clone(),
            prolly_root_ref: input.prolly_root_ref.clone(),
            prolly_subtree_refs: input.prolly_subtree_refs.clone(),
            mantle_blob_refs: input.mantle_blob_refs.clone(),
            retention_class: input.retention_class.clone(),
            owner_ref: input.owner_ref.clone(),
            policy_refs: input.policy_refs.clone(),
            evidence_refs: witness.evidence_refs().to_vec(),
            expires_at_tick: input.expires_at_tick,
            authority_witness: witness,
        };
        let receipt = self
            .ledger
            .register_hold(&req, now_tick)
            .map_err(|err| GcHoldError::RegistrationRejected(err.to_string()))?;
        self.sync_manifest_to_disk()?;
        debug_assert!(!input.hold_name.is_empty());
        debug_assert!(receipt.expires_at_tick == input.expires_at_tick);
        Ok(receipt)
    }

    /// Evaluate host garbage-collection sweep candidates against all active GC-root pins.
    #[must_use]
    pub fn evaluate_sweep(
        &self,
        candidates: &[molten_preserves_core::identity::ContentRef],
    ) -> molten_retention_core::continuity_holds::SweepProtectionReport {
        self.ledger.evaluate_sweep_candidates(candidates)
    }

    /// Release an active named hold ONLY when a canonical `molten-retention-core`
    /// [`VerifiedRetentionAuthorityWitness`] AND exact active `hold_ref` are presented. Preserves
    /// all active pins unchanged on denial.
    ///
    /// # Errors
    /// Returns [`GcHoldError`] fail-closed on missing/expired authority, unknown hold, or
    /// stale/drifted `hold_ref`.
    // r[impl molten.world_commit.mantle_cas_gc_root_coordination]
    pub fn release_hold(
        &mut self,
        authority: Option<VerifiedRetentionAuthorityWitness>,
        hold_name: &str,
        hold_ref: molten_preserves_core::identity::ContentRef,
        requester_ref: molten_preserves_core::identity::ContentRef,
        now_tick: u64,
    ) -> Result<molten_retention_core::continuity_holds::GcRootReleaseReceipt, GcHoldError> {
        let evidence_refs = authority.as_ref().map(|w| w.evidence_refs().to_vec()).unwrap_or_default();
        let req = molten_retention_core::continuity_holds::ContinuityHoldReleaseRequest {
            hold_name: hold_name.to_owned(),
            hold_ref,
            requester_ref,
            authority_evidence_refs: evidence_refs,
            authority_witness: authority,
        };
        let receipt = self.ledger.release_hold(&req, now_tick).map_err(|denial_receipt| {
            let reason = denial_receipt.release_reason.clone();
            GcHoldError::ReleaseDenied {
                reason,
                receipt: denial_receipt,
            }
        })?;
        self.sync_manifest_to_disk()?;
        Ok(receipt)
    }

    /// Deterministically expire holds whose `expires_at_tick <= now_tick` and update the persisted
    /// GC-root manifest.
    ///
    /// # Errors
    /// Returns [`GcHoldError`] on logical tick regression or manifest write failure.
    pub fn expire_holds(
        &mut self,
        now_tick: u64,
    ) -> Result<Vec<molten_retention_core::continuity_holds::GcRootReleaseReceipt>, GcHoldError> {
        let receipts = self.ledger.expire_holds(now_tick).map_err(|err| GcHoldError::ExpiryFailed(err.to_string()))?;
        self.sync_manifest_to_disk()?;
        Ok(receipts)
    }

    fn sync_manifest_to_disk(&self) -> Result<(), GcHoldError> {
        let Some(dir) = &self.state_dir else {
            return Ok(());
        };
        let manifest = self.ledger.gc_root_manifest();
        let bytes = molten_preserves_core::writer::encode_canonical(&manifest.value);
        let tmp_name = format!("{CONTINUITY_GC_ROOT_MANIFEST_FILENAME}.tmp");
        let mut opts = cap_std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true).follow(cap_fs_ext::FollowSymlinks::No);
        let mut file = dir
            .open_with(&tmp_name, &opts)
            .map_err(|err| GcHoldError::PersistenceFailed(format!("open temp manifest: {err}")))?;
        file.write_all(&bytes)
            .map_err(|err| GcHoldError::PersistenceFailed(format!("write temp manifest: {err}")))?;
        file.sync_all()
            .map_err(|err| GcHoldError::PersistenceFailed(format!("sync temp manifest: {err}")))?;
        drop(file);
        dir.rename(&tmp_name, dir, CONTINUITY_GC_ROOT_MANIFEST_FILENAME)
            .map_err(|err| GcHoldError::PersistenceFailed(format!("atomic rename manifest: {err}")))?;
        debug_assert!(!bytes.is_empty());
        debug_assert!(tmp_name.ends_with(".tmp"));
        Ok(())
    }
}
