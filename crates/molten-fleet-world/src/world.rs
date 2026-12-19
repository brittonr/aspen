//! Unified Fleet `WorldHead` Prolly-Tree state plane.
//!
//! Wraps `molten_core::prolly_map` (`build_map`, `plan_edits`, `point_read`, `validate_snapshot`)
//! and `molten_core::world_head` (`WorldBranchId`, `WorldCommitRef`) to produce ONE canonical
//! BLAKE3 `FleetWorldHead` Merkle root per epoch across the entire unified fleet namespace.

use std::collections::BTreeMap;

use molten_core::prolly_map::MapEdit;
use molten_core::prolly_map::MapSnapshot;
use molten_core::prolly_map::ProllyProfile;
use molten_core::prolly_map::ProllyRoot;
use molten_core::prolly_map::RootRef;
use molten_core::prolly_map::SemanticEntry;
use molten_core::prolly_map::build_map;
use molten_core::prolly_map::plan_edits;
use molten_core::prolly_map::point_read;
use molten_core::prolly_map::standard_prolly_profile;
use molten_core::prolly_map::validate_snapshot;
use molten_core::world_commit::WorldCommitRef;
use molten_core::world_head::WorldBranchId;
use serde::Deserialize;
use serde::Serialize;

use crate::digest::DigestRef;
use crate::digest::domain_hasher;
use crate::digest::finish_digest;
use crate::digest::hash_str;
use crate::error::FleetWorldError;
use crate::namespace::CasRootRecord;
use crate::namespace::FleetClaimRecord;
use crate::namespace::FleetNamespaceKey;
use crate::namespace::FleetPeerRecord;
use crate::namespace::FleetRecord;
use crate::namespace::HostGenerationRecord;
use crate::namespace::VaultCatalogRootRecord;
use crate::namespace::unit_scopes_overlap;

/// Domain separation tag for canonical fleet `WorldHead` digests.
pub const FLEET_WORLD_HEAD_DOMAIN: &str = "onixresearch.molten.fleet-world.head.v1";

/// Canonical BLAKE3 Merkle head committing the entire unified fleet state at one epoch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetWorldHead {
    pub branch_id: String,
    pub epoch: u64,
    pub prev_world_head: Option<DigestRef>,
    pub prolly_root_ref: String,
    pub tree_height: u16,
    pub entry_count: u32,
    pub world_head_digest: DigestRef,
}

impl FleetWorldHead {
    /// Derive the ONE canonical BLAKE3 `WorldHead` Merkle root for `(branch_id, epoch,
    /// prev_world_head, root)`.
    pub fn derive(
        branch_id: &WorldBranchId,
        epoch: u64,
        prev_world_head: Option<DigestRef>,
        root: &ProllyRoot,
    ) -> Result<Self, FleetWorldError> {
        let prolly_root_ref = DigestRef::parse("prolly_root_ref", root.root_ref.as_str())?;
        let world_head_digest = compute_world_head_digest(
            branch_id.as_str(),
            epoch,
            prev_world_head.as_ref(),
            prolly_root_ref.as_str(),
            root.height,
            root.entry_count,
        )?;
        Ok(Self {
            branch_id: branch_id.as_str().to_string(),
            epoch,
            prev_world_head,
            prolly_root_ref: prolly_root_ref.as_str().to_string(),
            tree_height: root.height,
            entry_count: root.entry_count,
            world_head_digest,
        })
    }

    /// Re-verify internal consistency of this head's branch id, Prolly root digest, and canonical
    /// digest.
    pub fn verify_self(&self) -> Result<(), FleetWorldError> {
        let _ = WorldBranchId::new(&self.branch_id)?;
        let _ = DigestRef::parse("prolly_root_ref", &self.prolly_root_ref)?;
        if let Some(prev) = &self.prev_world_head {
            let _ = DigestRef::parse_nonzero("prev_world_head", prev.as_str())?;
            if self.epoch == 0 {
                return Err(FleetWorldError::EpochViolation {
                    current: 0,
                    candidate: 0,
                    detail: "genesis epoch 0 must not carry a prev_world_head".to_string(),
                });
            }
        } else if self.epoch != 0 {
            return Err(FleetWorldError::EpochViolation {
                current: 0,
                candidate: self.epoch,
                detail: "non-genesis FleetWorldHead must carry a prev_world_head".to_string(),
            });
        }
        let expected = compute_world_head_digest(
            &self.branch_id,
            self.epoch,
            self.prev_world_head.as_ref(),
            &self.prolly_root_ref,
            self.tree_height,
            self.entry_count,
        )?;
        if expected != self.world_head_digest {
            return Err(FleetWorldError::InvalidDigest {
                field: "world_head_digest",
                detail: format!("expected `{expected}`, got `{}`", self.world_head_digest),
            });
        }
        Ok(())
    }

    /// Convert `branch_id` into `molten_core::world_head::WorldBranchId`.
    pub fn world_branch_id(&self) -> Result<WorldBranchId, FleetWorldError> {
        Ok(WorldBranchId::new(&self.branch_id)?)
    }

    /// Convert `world_head_digest` into `molten_core::world_commit::WorldCommitRef`.
    pub fn world_commit_ref(&self) -> Result<WorldCommitRef, FleetWorldError> {
        WorldCommitRef::new(self.world_head_digest.as_str()).map_err(|err| FleetWorldError::InvalidDigest {
            field: "world_head_digest",
            detail: format!("{err:?}"),
        })
    }

    /// Return the Prolly-Tree `RootRef`.
    pub fn prolly_root_ref(&self) -> RootRef {
        RootRef::new(self.prolly_root_ref.clone())
    }
}

/// Canonical domain-separated BLAKE3 digest for a `FleetWorldHead`.
pub fn compute_world_head_digest(
    branch_id: &str,
    epoch: u64,
    prev_world_head: Option<&DigestRef>,
    prolly_root_ref: &str,
    tree_height: u16,
    entry_count: u32,
) -> Result<DigestRef, FleetWorldError> {
    let mut hasher = domain_hasher(FLEET_WORLD_HEAD_DOMAIN)?;
    hash_str(&mut hasher, b"branch-id", branch_id)?;
    hasher.update_tagged_u64_le(b"epoch", epoch);
    match prev_world_head {
        Some(prev) => hash_str(&mut hasher, b"prev-world-head", prev.as_str())?,
        None => hash_str(&mut hasher, b"prev-world-head", "genesis")?,
    }
    hash_str(&mut hasher, b"prolly-root-ref", prolly_root_ref)?;
    hasher.update_tagged_u64_le(b"tree-height", u64::from(tree_height));
    hasher.update_tagged_u64_le(b"entry-count", u64::from(entry_count));
    Ok(finish_digest(hasher))
}

/// Verified, immutable, content-addressed Prolly-Tree state plane for the entire fleet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetWorldState {
    profile: ProllyProfile,
    snapshot: MapSnapshot,
    head: FleetWorldHead,
    records: BTreeMap<FleetNamespaceKey, FleetRecord>,
}

impl FleetWorldState {
    /// Create an empty, verified genesis fleet world state at epoch 0.
    pub fn genesis(branch_id: impl Into<String>) -> Result<Self, FleetWorldError> {
        let branch_id = WorldBranchId::new(branch_id)?;
        let profile = standard_prolly_profile()?;
        let built = build_map(&profile, &[])?;
        let head = FleetWorldHead::derive(&branch_id, 0, None, &built.snapshot.root)?;
        Ok(Self {
            profile,
            snapshot: built.snapshot,
            head,
            records: BTreeMap::new(),
        })
    }

    /// Reconstruct and cryptographically verify a [`FleetWorldState`] from a `MapSnapshot` and
    /// `FleetWorldHead`.
    ///
    /// Runs `molten_core::prolly_map::validate_snapshot`, decodes and validates every entry against
    /// canonical fleet namespace invariants, and checks that `head` matches the verified root.
    pub fn from_verified_snapshot(
        profile: ProllyProfile,
        snapshot: MapSnapshot,
        head: FleetWorldHead,
    ) -> Result<Self, FleetWorldError> {
        head.verify_self()?;
        let read = validate_snapshot(&profile, &snapshot)?;
        if read.root_ref.as_str() != head.prolly_root_ref
            || snapshot.root.height != head.tree_height
            || snapshot.root.entry_count != head.entry_count
        {
            return Err(FleetWorldError::DeltaVerificationFailed(format!(
                "ProllyRoot metadata mismatch: snapshot=(root={}, height={}, entries={}) head=(root={}, height={}, entries={})",
                read.root_ref.as_str(),
                snapshot.root.height,
                snapshot.root.entry_count,
                head.prolly_root_ref,
                head.tree_height,
                head.entry_count,
            )));
        }
        let mut records = BTreeMap::new();
        for entry in &read.entries {
            let key = FleetNamespaceKey::parse_bytes(&entry.key)?;
            let record = FleetRecord::decode_canonical(&key, &entry.value)?;
            records.insert(key, record);
        }
        Ok(Self {
            profile,
            snapshot,
            head,
            records,
        })
    }

    /// Return the canonical [`FleetWorldHead`] for this epoch.
    pub fn head(&self) -> &FleetWorldHead {
        &self.head
    }

    /// Return the active `ProllyProfile`.
    pub fn profile(&self) -> &ProllyProfile {
        &self.profile
    }

    /// Return the underlying verified `molten_core::prolly_map::MapSnapshot`.
    pub fn snapshot(&self) -> &MapSnapshot {
        &self.snapshot
    }

    /// Return all typed fleet records in canonical key order.
    pub fn records(&self) -> &BTreeMap<FleetNamespaceKey, FleetRecord> {
        &self.records
    }

    /// Perform a verified Prolly-Tree point read of raw canonical bytes for `key`.
    pub fn point_read_raw(&self, key: &FleetNamespaceKey) -> Result<Option<Vec<u8>>, FleetWorldError> {
        let entry = point_read(&self.profile, &self.snapshot, &key.to_key_bytes())?;
        Ok(entry.map(|item| item.value))
    }

    /// Lookup `fleet/hosts/<host>/desired-gen`.
    pub fn desired_gen(&self, host: &str) -> Option<&HostGenerationRecord> {
        let key = FleetNamespaceKey::host_desired_gen(host).ok()?;
        match self.records.get(&key) {
            Some(FleetRecord::HostDesiredGen(record)) => Some(record),
            _ => None,
        }
    }

    /// Lookup `fleet/hosts/<host>/blessed-gen`.
    pub fn blessed_gen(&self, host: &str) -> Option<&HostGenerationRecord> {
        let key = FleetNamespaceKey::host_blessed_gen(host).ok()?;
        match self.records.get(&key) {
            Some(FleetRecord::HostBlessedGen(record)) => Some(record),
            _ => None,
        }
    }

    /// Lookup `fleet/claims/<claim_id>`.
    pub fn claim(&self, claim_id: &str) -> Option<&FleetClaimRecord> {
        let key = FleetNamespaceKey::claim(claim_id).ok()?;
        match self.records.get(&key) {
            Some(FleetRecord::Claim(record)) => Some(record),
            _ => None,
        }
    }

    /// Return all claim records keyed by `claim_id` in deterministic sorted order.
    pub fn claims(&self) -> BTreeMap<String, &FleetClaimRecord> {
        self.records
            .iter()
            .filter_map(|(key, value)| match (key, value) {
                (FleetNamespaceKey::Claim(id), FleetRecord::Claim(record)) => Some((id.clone(), record)),
                _ => None,
            })
            .collect()
    }

    /// Return all claims active (non-expired) at `current_epoch` in deterministic sorted order.
    pub fn active_claims(&self, current_epoch: u64) -> Vec<&FleetClaimRecord> {
        self.claims().into_values().filter(|claim| claim.is_active_at(current_epoch)).collect()
    }

    /// Lookup `fleet/vault/catalog-root`.
    pub fn vault_catalog_root(&self) -> Option<&VaultCatalogRootRecord> {
        match self.records.get(&FleetNamespaceKey::VaultCatalogRoot) {
            Some(FleetRecord::VaultCatalogRoot(record)) => Some(record),
            _ => None,
        }
    }

    /// Lookup `fleet/peers/<host>`.
    pub fn peer(&self, host: &str) -> Option<&FleetPeerRecord> {
        let key = FleetNamespaceKey::peer(host).ok()?;
        match self.records.get(&key) {
            Some(FleetRecord::Peer(record)) => Some(record),
            _ => None,
        }
    }

    /// Return all registered peers keyed by `host` in deterministic sorted order.
    pub fn peers(&self) -> BTreeMap<String, &FleetPeerRecord> {
        self.records
            .iter()
            .filter_map(|(key, value)| match (key, value) {
                (FleetNamespaceKey::Peer(host), FleetRecord::Peer(record)) => Some((host.clone(), record)),
                _ => None,
            })
            .collect()
    }

    /// Lookup `fleet/cas-roots/<host>`.
    pub fn cas_root(&self, host: &str) -> Option<&CasRootRecord> {
        let key = FleetNamespaceKey::cas_root(host).ok()?;
        match self.records.get(&key) {
            Some(FleetRecord::CasRoot(record)) => Some(record),
            _ => None,
        }
    }

    /// Return all Mantle CAS root digests keyed by `host` in deterministic sorted order.
    pub fn cas_roots(&self) -> BTreeMap<String, &CasRootRecord> {
        self.records
            .iter()
            .filter_map(|(key, value)| match (key, value) {
                (FleetNamespaceKey::CasRoot(host), FleetRecord::CasRoot(record)) => Some((host.clone(), record)),
                _ => None,
            })
            .collect()
    }

    /// Atomically apply a batch of upserts and deletes through
    /// `molten_core::prolly_map::plan_edits`, requiring strict single-step
    /// `target_epoch == current.epoch + 1` progression via `checked_add` (preventing
    /// epoch-exhaustion jumps such as `u64::MAX`) and producing a new verified [`FleetWorldState`].
    pub fn apply_mutation_batch(
        &self,
        target_epoch: u64,
        upserts: &[FleetRecord],
        deletes: &[FleetNamespaceKey],
    ) -> Result<Self, FleetWorldError> {
        let Some(expected_next_epoch) = self.head.epoch.checked_add(1) else {
            return Err(FleetWorldError::EpochViolation {
                current: self.head.epoch,
                candidate: target_epoch,
                detail: "epoch counter exhausted (u64::MAX)".to_string(),
            });
        };
        if target_epoch != expected_next_epoch {
            return Err(FleetWorldError::EpochViolation {
                current: self.head.epoch,
                candidate: target_epoch,
                detail: format!(
                    "single-step target_epoch ({target_epoch}) must equal current_epoch + 1 ({expected_next_epoch})"
                ),
            });
        }
        let mut next_records = self.records.clone();
        let mut edits = Vec::with_capacity(upserts.len().saturating_add(deletes.len()));

        for key in deletes {
            if next_records.remove(key).is_some() {
                edits.push(MapEdit::Delete(key.to_key_bytes()));
            }
        }
        for record in upserts {
            let key = record.key()?;
            let encoded = record.encode_canonical()?;
            let entry = SemanticEntry {
                key: key.to_key_bytes(),
                value: encoded,
            };
            if next_records.contains_key(&key) {
                edits.push(MapEdit::Update(entry));
            } else {
                edits.push(MapEdit::Insert(entry));
            }
            next_records.insert(key, record.clone());
        }

        let plan = plan_edits(&self.profile, &self.snapshot, &edits)?;
        let branch_id = self.head.world_branch_id()?;
        let next_head = FleetWorldHead::derive(
            &branch_id,
            target_epoch,
            Some(self.head.world_head_digest.clone()),
            &plan.next.snapshot.root,
        )?;

        Ok(Self {
            profile: self.profile.clone(),
            snapshot: plan.next.snapshot,
            head: next_head,
            records: next_records,
        })
    }

    /// Register or update a direct-LAN peer at `fleet/peers/<host>`.
    pub fn with_peer(&self, target_epoch: u64, peer: FleetPeerRecord) -> Result<Self, FleetWorldError> {
        self.apply_mutation_batch(target_epoch, &[FleetRecord::Peer(peer)], &[])
    }

    /// Remove a peer at `fleet/peers/<host>`.
    pub fn without_peer(&self, target_epoch: u64, host: &str) -> Result<Self, FleetWorldError> {
        let key = FleetNamespaceKey::peer(host)?;
        if !self.records.contains_key(&key) {
            return Err(FleetWorldError::InvalidNamespaceKey {
                key: key.to_key_string(),
                detail: "cannot remove unknown peer".to_string(),
            });
        }
        self.apply_mutation_batch(target_epoch, &[], &[key])
    }

    /// Update the replicated encrypted Vault catalog root at `fleet/vault/catalog-root`.
    pub fn with_vault_catalog_root(
        &self,
        target_epoch: u64,
        record: VaultCatalogRootRecord,
    ) -> Result<Self, FleetWorldError> {
        if let Some(existing) = self.vault_catalog_root()
            && record.catalog_version < existing.catalog_version
        {
            return Err(FleetWorldError::EpochViolation {
                current: existing.catalog_version,
                candidate: record.catalog_version,
                detail: "vault catalog_version must not regress".to_string(),
            });
        }
        self.apply_mutation_batch(target_epoch, &[FleetRecord::VaultCatalogRoot(record)], &[])
    }

    /// Update a host's Mantle CAS root digest at `fleet/cas-roots/<host>`.
    pub fn with_cas_root(&self, target_epoch: u64, record: CasRootRecord) -> Result<Self, FleetWorldError> {
        self.apply_mutation_batch(target_epoch, &[FleetRecord::CasRoot(record)], &[])
    }

    /// Acquire or renew a fenced claim at `fleet/claims/<claim_id>`, enforcing strictly monotonic
    /// fencing tokens and rejecting overlapping unit-scope conflicts with another active holder.
    pub fn with_claim(&self, target_epoch: u64, claim: FleetClaimRecord) -> Result<Self, FleetWorldError> {
        claim.validate(&claim.claim_id)?;
        if !claim.is_active_at(target_epoch) {
            return Err(FleetWorldError::ClaimRejected {
                code: "expired-lease",
                detail: format!(
                    "claim `{}` lease_expiry_epoch ({}) must exceed target_epoch ({target_epoch})",
                    claim.claim_id, claim.lease_expiry_epoch
                ),
            });
        }
        if let Some(existing) = self.claim(&claim.claim_id) {
            if claim.fencing_token <= existing.fencing_token {
                return Err(FleetWorldError::ClaimRejected {
                    code: "stale-fencing-token",
                    detail: format!(
                        "claim `{}` fencing_token {} must exceed existing {}",
                        claim.claim_id, claim.fencing_token, existing.fencing_token
                    ),
                });
            }
            if existing.is_active_at(target_epoch) && existing.holder != claim.holder {
                return Err(FleetWorldError::ClaimRejected {
                    code: "claim-holder-conflict",
                    detail: format!(
                        "active claim `{}` is held by `{}`, cannot overwrite by `{}`",
                        claim.claim_id, existing.holder, claim.holder
                    ),
                });
            }
        }
        // Reject hierarchically overlapping unit scopes held by any other active claim from a different
        // holder.
        for active in self.active_claims(target_epoch) {
            if active.claim_id != claim.claim_id && active.holder != claim.holder {
                for existing_scope in &active.unit_scopes {
                    for candidate_scope in &claim.unit_scopes {
                        if unit_scopes_overlap(existing_scope, candidate_scope) {
                            return Err(FleetWorldError::ClaimRejected {
                                code: "unit-scope-overlap",
                                detail: format!(
                                    "unit scope `{candidate_scope}` overlaps active `{existing_scope}` held by `{}` via claim `{}`",
                                    active.holder, active.claim_id
                                ),
                            });
                        }
                    }
                }
            }
        }
        self.apply_mutation_batch(target_epoch, &[FleetRecord::Claim(claim)], &[])
    }

    /// Release a claim at `fleet/claims/<claim_id>`, requiring a valid fencing token `>= existing`.
    pub fn without_claim(
        &self,
        target_epoch: u64,
        claim_id: &str,
        fencing_token: u64,
    ) -> Result<Self, FleetWorldError> {
        let key = FleetNamespaceKey::claim(claim_id)?;
        let Some(existing) = self.claim(claim_id) else {
            return Err(FleetWorldError::ClaimRejected {
                code: "missing-claim",
                detail: format!("claim `{claim_id}` does not exist"),
            });
        };
        if fencing_token < existing.fencing_token {
            return Err(FleetWorldError::ClaimRejected {
                code: "stale-fencing-token",
                detail: format!(
                    "release fencing_token {fencing_token} is less than claim `{claim_id}` fencing_token {}",
                    existing.fencing_token
                ),
            });
        }
        self.apply_mutation_batch(target_epoch, &[], &[key])
    }
}
