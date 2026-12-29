//! Host-side Continuity GC-root hold manifest coordination & authority-gated release backed by
//! `cap-std` capability-rooted storage and `molten-retention-core::continuity_holds`.
//!
//! Uses a non-constructible [`VerifiedRetentionAuthorityWitness`] (private fields, zero
//! `Deserialize`) so callers cannot assert raw boolean authority without validated policy &
//! evidence references.
// r[impl molten.world_commit.continuity_snapshot_retention]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]

use std::io::Write as _;

use cap_fs_ext::OpenOptionsFollowExt as _;
use molten_preserves_core::identity::ContentRef;
use molten_preserves_core::writer::encode_canonical;
use molten_retention_core::continuity_holds::ContinuityHoldReleaseRequest;
use molten_retention_core::continuity_holds::ContinuityRetentionLedger;
use molten_retention_core::continuity_holds::ContinuitySnapshotHoldRequest;
use molten_retention_core::continuity_holds::GcRootManifest;
use molten_retention_core::continuity_holds::GcRootRegistrationReceipt;
use molten_retention_core::continuity_holds::GcRootReleaseReceipt;
use molten_retention_core::continuity_holds::MantleCasBlobRef;
use molten_retention_core::continuity_holds::SweepProtectionReport;

/// Filename of the canonical packed Preserves Mantle CAS GC-root manifest inside the coordinator
/// directory.
pub const CONTINUITY_GC_ROOT_MANIFEST_FILENAME: &str = "mantle-cas-gc-root-manifest.preserves";

/// Typed fail-closed errors for host Continuity GC-root hold coordination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostGcHoldError {
    MissingAuthorityWitness,
    InvalidAuthorityGrant(&'static str),
    AuthorityExpired {
        expires_at_tick: u64,
        now_tick: u64,
    },
    RegistrationRejected(String),
    ReleaseDenied {
        reason: String,
        receipt: Box<GcRootReleaseReceipt>,
    },
    PersistenceFailed(String),
    ExpiryFailed(String),
}

impl core::fmt::Display for HostGcHoldError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingAuthorityWitness => {
                f.write_str("continuity GC-root operation requires a verified retention authority witness")
            }
            Self::InvalidAuthorityGrant(reason) => write!(f, "invalid retention authority grant: {reason}"),
            Self::AuthorityExpired {
                expires_at_tick,
                now_tick,
            } => write!(f, "retention authority grant expired at tick {expires_at_tick} (now {now_tick})"),
            Self::RegistrationRejected(msg) => write!(f, "continuity snapshot hold registration denied: {msg}"),
            Self::ReleaseDenied { reason, .. } => write!(f, "continuity snapshot hold release denied: {reason}"),
            Self::PersistenceFailed(msg) => write!(f, "GC-root manifest persistence failed: {msg}"),
            Self::ExpiryFailed(msg) => write!(f, "continuity snapshot hold expiry failed: {msg}"),
        }
    }
}

impl core::error::Error for HostGcHoldError {}

/// Non-constructible witness proving retention authority was explicitly validated before
/// registering or releasing a Continuity GC-root hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRetentionAuthorityWitness {
    authority_ref: ContentRef,
    policy_refs: Vec<ContentRef>,
    evidence_refs: Vec<ContentRef>,
    expires_at_tick: u64,
}

impl VerifiedRetentionAuthorityWitness {
    /// Mint a verified retention authority witness after checking canonical `blake3:` refs and
    /// finite unexpired horizon against injected logical time `now_tick`.
    ///
    /// # Errors
    /// Returns [`HostGcHoldError`] fail-closed if policy/evidence refs are empty or the grant is
    /// expired.
    pub fn verify(
        authority_ref: ContentRef,
        policy_refs: Vec<ContentRef>,
        evidence_refs: Vec<ContentRef>,
        expires_at_tick: u64,
        now_tick: u64,
    ) -> Result<Self, HostGcHoldError> {
        if policy_refs.is_empty() {
            return Err(HostGcHoldError::InvalidAuthorityGrant("policy_refs must not be empty"));
        }
        if evidence_refs.is_empty() {
            return Err(HostGcHoldError::InvalidAuthorityGrant("evidence_refs must not be empty"));
        }
        if expires_at_tick <= now_tick {
            return Err(HostGcHoldError::AuthorityExpired {
                expires_at_tick,
                now_tick,
            });
        }
        Ok(Self {
            authority_ref,
            policy_refs,
            evidence_refs,
            expires_at_tick,
        })
    }

    #[must_use]
    pub const fn authority_ref(&self) -> &ContentRef {
        &self.authority_ref
    }

    #[must_use]
    pub fn policy_refs(&self) -> &[ContentRef] {
        &self.policy_refs
    }

    #[must_use]
    pub fn evidence_refs(&self) -> &[ContentRef] {
        &self.evidence_refs
    }

    #[must_use]
    pub const fn expires_at_tick(&self) -> u64 {
        self.expires_at_tick
    }

    fn check_active(&self, now_tick: u64) -> Result<(), HostGcHoldError> {
        if self.expires_at_tick <= now_tick {
            return Err(HostGcHoldError::AuthorityExpired {
                expires_at_tick: self.expires_at_tick,
                now_tick,
            });
        }
        Ok(())
    }
}

/// Host request to pin a Continuity/Workspace or forensic `WorldCommit` closure in Mantle CAS GC
/// roots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostSnapshotHoldInput {
    pub hold_name: String,
    pub commit_ref: ContentRef,
    pub prolly_root_ref: ContentRef,
    pub prolly_subtree_refs: Vec<ContentRef>,
    pub mantle_blob_refs: Vec<MantleCasBlobRef>,
    pub retention_class: String,
    pub owner_ref: ContentRef,
    pub expires_at_tick: u64,
}

/// Capability-rooted host coordinator managing Continuity GC-root manifests (`onixos-gc.timer`)
/// over `cap-std` storage and [`ContinuityRetentionLedger`].
// r[impl molten.world_commit.continuity_snapshot_retention]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]
#[derive(Debug)]
pub struct HostContinuityGcRootCoordinator {
    state_dir: Option<cap_std::fs::Dir>,
    ledger: ContinuityRetentionLedger,
}

impl HostContinuityGcRootCoordinator {
    /// Create a host GC-root coordinator persisting canonical packed Preserves manifests atomically
    /// inside `state_dir`.
    #[must_use]
    pub fn with_cap_dir(state_dir: cap_std::fs::Dir) -> Self {
        Self {
            state_dir: Some(state_dir),
            ledger: ContinuityRetentionLedger::new(),
        }
    }

    /// Create an in-memory host GC-root coordinator (for pure deterministic replay & tests).
    #[must_use]
    pub fn in_memory() -> Self {
        Self {
            state_dir: None,
            ledger: ContinuityRetentionLedger::new(),
        }
    }

    #[must_use]
    pub const fn ledger(&self) -> &ContinuityRetentionLedger {
        &self.ledger
    }

    #[must_use]
    pub fn current_manifest(&self) -> GcRootManifest {
        self.ledger.gc_root_manifest()
    }

    /// Register a named Continuity/forensic snapshot hold using a verified authority witness,
    /// persisting the updated canonical GC-root manifest atomically.
    ///
    /// # Errors
    /// Returns [`HostGcHoldError`] fail-closed if authority is missing/expired, closure refs are
    /// invalid/empty, or manifest persistence fails.
    // r[impl molten.world_commit.continuity_snapshot_retention]
    // r[impl molten.world_commit.mantle_cas_gc_root_coordination]
    pub fn register_hold(
        &mut self,
        authority: Option<&VerifiedRetentionAuthorityWitness>,
        input: &HostSnapshotHoldInput,
        now_tick: u64,
    ) -> Result<GcRootRegistrationReceipt, HostGcHoldError> {
        let witness = authority.ok_or(HostGcHoldError::MissingAuthorityWitness)?;
        witness.check_active(now_tick)?;

        let req = build_ledger_hold_request(witness, input);
        let receipt = self
            .ledger
            .register_hold(&req, now_tick)
            .map_err(|err| HostGcHoldError::RegistrationRejected(err.to_string()))?;
        self.sync_manifest_to_disk()?;
        Ok(receipt)
    }

    /// Evaluate host garbage-collection sweep candidates against all active GC-root pins.
    #[must_use]
    pub fn evaluate_sweep(&self, candidates: &[ContentRef]) -> SweepProtectionReport {
        self.ledger.evaluate_sweep_candidates(candidates)
    }

    /// Release an active named hold ONLY when a verified retention authority witness AND exact
    /// active `hold_ref` are presented. Preserves all active pins unchanged on denial.
    ///
    /// # Errors
    /// Returns [`HostGcHoldError`] fail-closed on missing/expired authority, unknown hold, or
    /// stale/drifted `hold_ref`.
    // r[impl molten.world_commit.mantle_cas_gc_root_coordination]
    pub fn release_hold(
        &mut self,
        authority: Option<&VerifiedRetentionAuthorityWitness>,
        hold_name: &str,
        hold_ref: ContentRef,
        requester_ref: ContentRef,
        now_tick: u64,
    ) -> Result<GcRootReleaseReceipt, HostGcHoldError> {
        let (has_auth, evidence_refs) = match authority {
            Some(witness) => {
                witness.check_active(now_tick)?;
                (true, witness.evidence_refs().to_vec())
            }
            None => (false, Vec::new()),
        };

        let req = ContinuityHoldReleaseRequest {
            hold_name: hold_name.to_owned(),
            hold_ref,
            requester_ref,
            authority_evidence_refs: evidence_refs,
            has_retention_authority: has_auth,
        };
        let receipt = self.ledger.release_hold(&req, now_tick).map_err(|denial_receipt| {
            let reason = denial_receipt.release_reason.clone();
            HostGcHoldError::ReleaseDenied {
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
    /// Returns [`HostGcHoldError`] on logical tick regression or manifest write failure.
    pub fn expire_holds(&mut self, now_tick: u64) -> Result<Vec<GcRootReleaseReceipt>, HostGcHoldError> {
        let receipts =
            self.ledger.expire_holds(now_tick).map_err(|err| HostGcHoldError::ExpiryFailed(err.to_string()))?;
        self.sync_manifest_to_disk()?;
        Ok(receipts)
    }

    fn sync_manifest_to_disk(&self) -> Result<(), HostGcHoldError> {
        let Some(dir) = &self.state_dir else {
            return Ok(());
        };
        let manifest = self.ledger.gc_root_manifest();
        let bytes = encode_canonical(&manifest.value);
        let tmp_name = format!("{CONTINUITY_GC_ROOT_MANIFEST_FILENAME}.tmp");
        let mut opts = cap_std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true).follow(cap_fs_ext::FollowSymlinks::No);
        let mut file = dir
            .open_with(&tmp_name, &opts)
            .map_err(|err| HostGcHoldError::PersistenceFailed(format!("open temp manifest: {err}")))?;
        file.write_all(&bytes)
            .map_err(|err| HostGcHoldError::PersistenceFailed(format!("write temp manifest: {err}")))?;
        file.sync_all()
            .map_err(|err| HostGcHoldError::PersistenceFailed(format!("sync temp manifest: {err}")))?;
        drop(file);
        dir.rename(&tmp_name, dir, CONTINUITY_GC_ROOT_MANIFEST_FILENAME)
            .map_err(|err| HostGcHoldError::PersistenceFailed(format!("atomic rename manifest: {err}")))?;
        Ok(())
    }
}

fn build_ledger_hold_request(
    witness: &VerifiedRetentionAuthorityWitness,
    input: &HostSnapshotHoldInput,
) -> ContinuitySnapshotHoldRequest {
    ContinuitySnapshotHoldRequest {
        hold_name: input.hold_name.clone(),
        commit_ref: input.commit_ref.clone(),
        prolly_root_ref: input.prolly_root_ref.clone(),
        prolly_subtree_refs: input.prolly_subtree_refs.clone(),
        mantle_blob_refs: input.mantle_blob_refs.clone(),
        retention_class: input.retention_class.clone(),
        owner_ref: input.owner_ref.clone(),
        policy_refs: witness.policy_refs().to_vec(),
        evidence_refs: witness.evidence_refs().to_vec(),
        expires_at_tick: input.expires_at_tick,
        has_authority: true,
    }
}
