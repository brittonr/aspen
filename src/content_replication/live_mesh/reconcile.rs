//! Durable receiver-state reconciliation ledger for `Uncertain` replication transfers.
//!
//! Prevents blind automatic retry while an `Uncertain` deficit has not been reconciled
//! against the receiver's independently verified handle-rooted durable blob store.

// r[impl molten.content_replication.live_pooled_mesh_transfer]

/// Retained hold for a transfer whose terminal outcome was classified `Uncertain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UncertainDeficitHold {
    pub operation_id: String,
    pub content_ref: String,
    pub target_peer: String,
    pub expected_bytes: u64,
    pub evidence_ref: String,
}

/// Result of reconciling an `Uncertain` transfer against the receiver's durable store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DurableReconciliationOutcome {
    /// Receiver's durable store independently verified the exact BLAKE3 blob and length;
    /// the deficit is already satisfied without re-transferring.
    AlreadyDurablyPresent {
        content_ref: String,
        target_peer: String,
        verified_bytes: u64,
        reconciliation_ref: String,
    },
    /// Receiver's durable store independently confirmed the blob is absent; the hold is
    /// lifted so a fresh bounded repair attempt may proceed.
    ConfirmedAbsentRetryAdmitted {
        content_ref: String,
        target_peer: String,
        reconciliation_ref: String,
    },
}

/// Bounded ledger tracking unresolved `Uncertain` `(target_peer, content_ref)` deficits.
#[derive(Debug, Clone, Default)]
pub struct DurableReconciliationLedger {
    holds: std::collections::BTreeMap<(String, String), UncertainDeficitHold>,
}

/// Target peer and content reference for reconciliation queries and operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerObjectTarget<'a> {
    pub target_peer: &'a str,
    pub content_ref: &'a str,
}

impl DurableReconciliationLedger {
    /// Record an unresolved `Uncertain` deficit hold, blocking blind retries until reconciled.
    pub fn record_uncertain(&mut self, hold: UncertainDeficitHold) {
        let key = (hold.target_peer.clone(), hold.content_ref.clone());
        self.holds.insert(key, hold);
    }

    /// Whether `target` currently has an unreconciled `Uncertain` hold.
    #[must_use]
    pub fn is_blocked_pending_reconciliation(&self, target: PeerObjectTarget<'_>) -> bool {
        self.holds.contains_key(&(target.target_peer.to_owned(), target.content_ref.to_owned()))
    }

    /// Inspect an active `Uncertain` hold, if any.
    #[must_use]
    pub fn get_hold(&self, target: PeerObjectTarget<'_>) -> Option<&UncertainDeficitHold> {
        self.holds.get(&(target.target_peer.to_owned(), target.content_ref.to_owned()))
    }

    /// All currently unreconciled `Uncertain` deficit holds.
    #[must_use]
    pub fn pending_holds(&self) -> Vec<&UncertainDeficitHold> {
        self.holds.values().collect()
    }

    /// Reconcile an unresolved `Uncertain` deficit by independently verifying `receiver_store`
    /// through its capability-rooted directory handle.
    pub fn reconcile_against_store(
        &mut self,
        target: PeerObjectTarget<'_>,
        receiver_store: &crate::blocks::PersistentBlobStore,
    ) -> crate::failures::Result<DurableReconciliationOutcome> {
        let key = (target.target_peer.to_owned(), target.content_ref.to_owned());
        let hold = self.holds.get(&key).cloned().ok_or_else(|| {
            crate::failures::Failure::invalid_harness(format!(
                "no pending uncertain hold for peer {} and content {}",
                target.target_peer, target.content_ref
            ))
        })?;
        debug_assert_eq!(hold.content_ref, target.content_ref);
        if receiver_store.contains_verified(target.content_ref)? {
            let verified = receiver_store.get_verified(target.content_ref, Some(hold.expected_bytes))?;
            let verified_bytes = u64::try_from(verified.len()).map_err(|_| {
                crate::failures::Failure::invalid_harness("reconciled durable blob length does not fit u64")
            })?;
            let reconciliation_ref = reconciliation_evidence_ref(target, "present", verified_bytes);
            self.holds.remove(&key);
            debug_assert!(!self.holds.contains_key(&key));
            return Ok(DurableReconciliationOutcome::AlreadyDurablyPresent {
                content_ref: target.content_ref.to_owned(),
                target_peer: target.target_peer.to_owned(),
                verified_bytes,
                reconciliation_ref,
            });
        }
        let reconciliation_ref = reconciliation_evidence_ref(target, "absent", 0);
        self.holds.remove(&key);
        debug_assert!(!self.holds.contains_key(&key));
        Ok(DurableReconciliationOutcome::ConfirmedAbsentRetryAdmitted {
            content_ref: target.content_ref.to_owned(),
            target_peer: target.target_peer.to_owned(),
            reconciliation_ref,
        })
    }
}

fn reconciliation_evidence_ref(target: PeerObjectTarget<'_>, state: &str, bytes: u64) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"onixresearch.molten.content-replication.durable-reconciliation.v1\0");
    hasher.update(target.target_peer.as_bytes());
    hasher.update(b"\0");
    hasher.update(target.content_ref.as_bytes());
    hasher.update(b"\0");
    hasher.update(state.as_bytes());
    hasher.update(&bytes.to_le_bytes());
    crate::codec::content_ref_from_blake3_hash(hasher.finalize())
}
