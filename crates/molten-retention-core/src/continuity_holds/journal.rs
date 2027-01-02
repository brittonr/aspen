//! Pure `#![no_std]` Continuity snapshot retention hold ledger and Mantle CAS GC-root coordinator.

use super::model::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Maximum number of GC sweep candidates evaluated in a single sweep-protection pass.
/// Any candidates beyond this cap are excluded from `sweep_eligible_refs` (fail-safe: zero
/// unverified sweeps).
pub const MAX_SWEEP_CANDIDATES: usize = 65_536;

/// Pure `#![no_std]` ledger coordinating named Continuity snapshot holds, Mantle CAS GC-root
/// manifests, authority-gated hold releases, and bounded TTL expiry via injected logical time.
// r[impl molten.world_commit.continuity_snapshot_retention]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContinuityHoldLedger {
    logical_tick: u64,
    holds: alloc::collections::BTreeMap<String, ContinuitySnapshotHold>,
}

impl ContinuityHoldLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn active_hold(&self, hold_name: &str) -> Option<&ContinuitySnapshotHold> {
        self.holds.get(hold_name)
    }

    /// Registers a named retention hold at injected logical time `now_tick` and emits a canonical
    /// Mantle CAS GC-root registration receipt.
    pub fn register_hold(
        &mut self,
        request: &ContinuitySnapshotHoldRequest,
        now_tick: u64,
    ) -> crate::failure::Result<GcRootRegistrationReceipt> {
        self.advance_tick(now_tick)?;
        validate_hold_request(request, now_tick)?;
        if self.holds.contains_key(&request.hold_name) {
            return Err(crate::failure::KernelError::invalid_harness(format!(
                "continuity retention hold `{}` already exists",
                request.hold_name
            )));
        }
        if self.holds.len() >= MAX_CONTINUITY_HOLDS {
            return Err(crate::failure::KernelError::invalid_harness(
                "continuity retention hold table capacity exceeded",
            ));
        }

        let mut prolly_subtree_refs = request.prolly_subtree_refs.clone();
        prolly_subtree_refs.sort();
        prolly_subtree_refs.dedup();
        let mut mantle_blob_refs = request.mantle_blob_refs.clone();
        mantle_blob_refs.sort();
        mantle_blob_refs.dedup();
        let mut policy_refs = request.policy_refs.clone();
        policy_refs.sort();
        policy_refs.dedup();
        let mut evidence_refs = request.evidence_refs.clone();
        evidence_refs.sort();
        evidence_refs.dedup();

        let hold_ref = super::codec::canonical_hold_ref(request, now_tick);
        let hold = ContinuitySnapshotHold {
            hold_name: request.hold_name.clone(),
            hold_ref,
            commit_ref: request.commit_ref.clone(),
            prolly_root_ref: request.prolly_root_ref.clone(),
            prolly_subtree_refs,
            mantle_blob_refs,
            retention_class: request.retention_class.clone(),
            owner_ref: request.owner_ref.clone(),
            policy_refs,
            evidence_refs,
            registered_at_tick: now_tick,
            expires_at_tick: request.expires_at_tick,
        };
        self.holds.insert(hold.hold_name.clone(), hold.clone());
        let manifest = self.gc_root_manifest();
        debug_assert!(self.holds.contains_key(&hold.hold_name));
        debug_assert!(self.holds.len() <= MAX_CONTINUITY_HOLDS);
        Ok(super::codec::build_registration_receipt(&hold, &manifest.manifest_ref))
    }

    /// Computes the canonical sorted Mantle CAS GC-root manifest covering every active hold's
    /// commit, Prolly state root, Prolly subtree nodes, Mantle CAS blobs, and Bao outboards.
    pub fn gc_root_manifest(&self) -> GcRootManifest {
        let mut hold_refs = alloc::collections::BTreeSet::new();
        let mut commits = alloc::collections::BTreeSet::new();
        let mut prolly = alloc::collections::BTreeSet::new();
        let mut blobs = alloc::collections::BTreeSet::new();
        for hold in self.holds.values() {
            hold_refs.insert(hold.hold_ref.clone());
            commits.insert(hold.commit_ref.clone());
            prolly.insert(hold.prolly_root_ref.clone());
            for node in &hold.prolly_subtree_refs {
                prolly.insert(node.clone());
            }
            for blob in &hold.mantle_blob_refs {
                blobs.insert(blob.blob_ref.clone());
                if let Some(bao) = &blob.bao_outboard_ref {
                    blobs.insert(bao.clone());
                }
            }
        }
        let active_hold_refs: Vec<molten_preserves_core::identity::ContentRef> = hold_refs.into_iter().collect();
        let protected_commit_refs: Vec<molten_preserves_core::identity::ContentRef> = commits.into_iter().collect();
        let protected_prolly_refs: Vec<molten_preserves_core::identity::ContentRef> = prolly.into_iter().collect();
        let protected_mantle_blob_refs: Vec<molten_preserves_core::identity::ContentRef> = blobs.into_iter().collect();
        let value = super::codec::build_manifest_value(
            &active_hold_refs,
            &protected_commit_refs,
            &protected_prolly_refs,
            &protected_mantle_blob_refs,
        );
        debug_assert_eq!(active_hold_refs.len(), self.holds.len());
        debug_assert!(protected_commit_refs.len() <= self.holds.len());
        GcRootManifest {
            manifest_ref: molten_preserves_core::identity::ContentRef::of_value(&value),
            active_hold_refs,
            protected_commit_refs,
            protected_prolly_refs,
            protected_mantle_blob_refs,
            value,
        }
    }

    /// Evaluates host garbage-collection candidates against all active retention holds so host GC
    /// sweeps ZERO commits, Prolly pages, or Mantle CAS blobs covered by any active hold.
    pub fn evaluate_sweep_candidates(
        &self,
        candidates: &[molten_preserves_core::identity::ContentRef],
    ) -> SweepProtectionReport {
        let manifest = self.gc_root_manifest();
        let mut protected_set: alloc::collections::BTreeSet<&molten_preserves_core::identity::ContentRef> =
            alloc::collections::BTreeSet::new();
        for r in manifest
            .protected_commit_refs
            .iter()
            .chain(manifest.protected_prolly_refs.iter())
            .chain(manifest.protected_mantle_blob_refs.iter())
        {
            protected_set.insert(r);
        }
        let bounded = &candidates[..candidates.len().min(MAX_SWEEP_CANDIDATES)];
        let mut protected_refs = Vec::with_capacity(bounded.len());
        let mut sweep_eligible_refs = Vec::with_capacity(bounded.len());
        for candidate in bounded {
            if protected_set.contains(candidate) {
                if protected_refs.len() < MAX_SWEEP_CANDIDATES {
                    protected_refs.push(candidate.clone());
                }
            } else if sweep_eligible_refs.len() < MAX_SWEEP_CANDIDATES {
                sweep_eligible_refs.push(candidate.clone());
            }
        }
        protected_refs.sort();
        protected_refs.dedup();
        sweep_eligible_refs.sort();
        sweep_eligible_refs.dedup();
        debug_assert!(protected_refs.len() <= MAX_SWEEP_CANDIDATES);
        debug_assert!(sweep_eligible_refs.len() <= MAX_SWEEP_CANDIDATES);
        SweepProtectionReport {
            manifest_ref: manifest.manifest_ref,
            protected_refs,
            sweep_eligible_refs,
        }
    }

    /// Releases an active hold only when affirmative retention authority evidence and an exact
    /// matching `hold_ref` are supplied. On denial, preserves all active pins unchanged and
    /// returns a canonical `decision = "deny"` release receipt inside `Err`.
    pub fn release_hold(
        &mut self,
        request: &ContinuityHoldReleaseRequest,
        now_tick: u64,
    ) -> core::result::Result<GcRootReleaseReceipt, Box<GcRootReleaseReceipt>> {
        if now_tick < self.logical_tick {
            let manifest = self.gc_root_manifest();
            return Err(Box::new(deny_release(request, "logical-tick-regression", &manifest.manifest_ref)));
        }
        self.logical_tick = now_tick;
        let manifest_before = self.gc_root_manifest();
        if let Some(denial_reason) = validate_release_authority_witness(request, now_tick) {
            return Err(Box::new(deny_release(request, denial_reason, &manifest_before.manifest_ref)));
        }
        let Some(existing) = self.holds.get(&request.hold_name) else {
            return Err(Box::new(deny_release(request, "unknown-hold", &manifest_before.manifest_ref)));
        };
        if existing.hold_ref != request.hold_ref {
            return Err(Box::new(deny_release(request, "stale-hold-ref", &manifest_before.manifest_ref)));
        }
        self.holds.remove(&request.hold_name);
        let manifest_after = self.gc_root_manifest();
        debug_assert!(!self.holds.contains_key(&request.hold_name));
        debug_assert_eq!(self.logical_tick, now_tick);
        Ok(super::codec::build_release_receipt(super::codec::ReleaseReceiptInput {
            decision: "pass",
            hold_name: &request.hold_name,
            hold_ref: &request.hold_ref,
            release_reason: "authority-approved-release",
            manifest_ref: &manifest_after.manifest_ref,
        }))
    }

    /// Deterministically expires holds whose `expires_at_tick <= now_tick` using injected logical
    /// time so abandoned device holds cannot leak Mantle CAS GC roots indefinitely.
    pub fn expire_holds(&mut self, now_tick: u64) -> crate::failure::Result<Vec<GcRootReleaseReceipt>> {
        self.advance_tick(now_tick)?;
        let expired: Vec<(String, molten_preserves_core::identity::ContentRef)> = self
            .holds
            .iter()
            .filter(|(_, hold)| hold.expires_at_tick <= now_tick)
            .map(|(name, hold)| (name.clone(), hold.hold_ref.clone()))
            .collect();
        for (name, _) in &expired {
            self.holds.remove(name);
        }
        let manifest_after = self.gc_root_manifest();
        let receipts: Vec<_> = expired
            .into_iter()
            .map(|(name, hold_ref)| {
                super::codec::build_release_receipt(super::codec::ReleaseReceiptInput {
                    decision: "pass",
                    hold_name: &name,
                    hold_ref: &hold_ref,
                    release_reason: "ttl-expired",
                    manifest_ref: &manifest_after.manifest_ref,
                })
            })
            .collect();
        debug_assert!(self.holds.values().all(|h| h.expires_at_tick > now_tick));
        debug_assert_eq!(self.logical_tick, now_tick);
        Ok(receipts)
    }

    fn advance_tick(&mut self, now_tick: u64) -> crate::failure::Result<()> {
        if now_tick < self.logical_tick {
            return Err(crate::failure::KernelError::invalid_harness(
                "logical tick regressed in continuity retention ledger",
            ));
        }
        self.logical_tick = now_tick;
        Ok(())
    }
}

fn deny_release(
    request: &ContinuityHoldReleaseRequest,
    release_reason: &str,
    manifest_ref: &molten_preserves_core::identity::ContentRef,
) -> GcRootReleaseReceipt {
    super::codec::build_release_receipt(super::codec::ReleaseReceiptInput {
        decision: "deny",
        hold_name: &request.hold_name,
        hold_ref: &request.hold_ref,
        release_reason,
        manifest_ref,
    })
}

fn validate_release_authority_witness(request: &ContinuityHoldReleaseRequest, now_tick: u64) -> Option<&'static str> {
    let Some(witness) = request.authority_witness.as_ref() else {
        return Some("missing-retention-authority");
    };
    if request.authority_evidence_refs.is_empty() || witness.evidence_refs().is_empty() {
        return Some("missing-retention-authority");
    }
    if witness.action() != super::permit::HoldAuthorityAction::ReleaseHold {
        return Some("invalid-retention-authority-action");
    }
    if !witness.is_valid_at(now_tick) {
        return Some("expired-retention-authority-witness");
    }
    if witness.actor_ref() != &request.requester_ref
        || witness.target_hold_name() != request.hold_name
        || witness.target_hold_ref() != Some(&request.hold_ref)
    {
        return Some("retention-authority-binding-mismatch");
    }
    debug_assert_eq!(witness.action(), super::permit::HoldAuthorityAction::ReleaseHold);
    debug_assert!(witness.is_valid_at(now_tick));
    None
}
