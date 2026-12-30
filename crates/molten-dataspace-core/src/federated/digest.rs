//! Signed anti-entropy digest and monotonic fence+tombstone delta application (`#![no_std]` +
//! `alloc`).
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use molten_preserves_core::build::*;

use super::faults::*;
use super::machine::*;
use super::model::*;
use super::reconcile::*;
use super::session::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const TOMBSTONE_FINGERPRINT_DOMAIN: &str = "molten.federated_dataspace.tombstones_fingerprint.v1";
const FENCE_FINGERPRINT_DOMAIN: &str = "molten.federated_dataspace.fences_fingerprint.v1";
const DIGEST_MAC_DOMAIN: &str = "molten.federated_dataspace.signed_digest_mac.v1";
const ANTI_ENTROPY_DIGEST_LABEL: &str = "federated-anti-entropy-digest-v1";

/// Canonical anti-entropy digest summarizing a replica's full state (assertions + tombstones +
/// session fences).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AntiEntropyDigest {
    pub origin_node: String,
    pub logical_tick: u64,
    pub assertion_count: usize,
    pub tombstone_count: usize,
    pub root_fingerprint: String,
    pub tombstones_fingerprint: String,
    pub fences_fingerprint: String,
}

impl AntiEntropyDigest {
    /// Canonical packed Preserves value for deterministic signing and content-addressing.
    pub fn to_packed(&self) -> molten_preserves_core::model::PackedValue {
        record(ANTI_ENTROPY_DIGEST_LABEL, vec![
            string(&self.origin_node),
            u64_value(self.logical_tick),
            u64_value(self.assertion_count as u64),
            u64_value(self.tombstone_count as u64),
            string(&self.root_fingerprint),
            string(&self.tombstones_fingerprint),
            string(&self.fences_fingerprint),
        ])
    }

    /// Canonical packed Preserves bytes signed by the replica's key.
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        molten_preserves_core::writer::encode_canonical(&self.to_packed())
    }

    /// Canonical `blake3:<hex>` digest reference.
    pub fn digest_ref(&self) -> String {
        canonical_hash(&self.to_packed())
    }
}

/// Signed anti-entropy digest envelope authenticating a peer's state summary before reconciliation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedAntiEntropyDigest {
    pub digest: AntiEntropyDigest,
    pub signer_key_id: String,
    pub signature: Vec<u8>,
}

impl SignedAntiEntropyDigest {
    /// Verifies `self` against an external cryptographic verifier closure
    /// `(signer_key_id, canonical_signing_bytes, signature) -> bool`.
    pub fn verify_with<F>(&self, verifier: F) -> Result<(), FederatedDataspaceError>
    where F: FnOnce(&str, &[u8], &[u8]) -> bool {
        if self.signer_key_id.is_empty() || self.signature.is_empty() {
            return Err(FederatedDataspaceError::InvalidAntiEntropySignature {
                origin_node: self.digest.origin_node.clone(),
                signer_key_id: self.signer_key_id.clone(),
            });
        }
        let payload = self.digest.canonical_signing_bytes();
        if !verifier(&self.signer_key_id, &payload, &self.signature) {
            return Err(FederatedDataspaceError::InvalidAntiEntropySignature {
                origin_node: self.digest.origin_node.clone(),
                signer_key_id: self.signer_key_id.clone(),
            });
        }
        Ok(())
    }
}

/// Pure `#![no_std]` domain-keyed MAC tag helper for deterministic simulation signing/verification.
pub fn compute_digest_mac(shared_secret: &[u8], signer_key_id: &str, payload: &[u8]) -> Vec<u8> {
    let mut material = Vec::with_capacity(shared_secret.len() + signer_key_id.len() + payload.len() + 16);
    material.extend_from_slice(&(shared_secret.len() as u64).to_le_bytes());
    material.extend_from_slice(shared_secret);
    material.extend_from_slice(&(signer_key_id.len() as u64).to_le_bytes());
    material.extend_from_slice(signer_key_id.as_bytes());
    material.extend_from_slice(payload);
    molten_preserves_core::identity::domain_ref(DIGEST_MAC_DOMAIN, &material).into_string().into_bytes()
}

/// Summary of applying a range delta during anti-entropy catch-up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AntiEntropyApplyReport {
    pub merge: GossipMergeReport,
    pub fences_advanced: usize,
    pub stale_assertions_pruned: usize,
}

impl FederatedDataspaceState {
    /// Produces the full-state [`AntiEntropyDigest`] summarizing assertions, tombstones, and
    /// monotonic session fences.
    pub fn anti_entropy_digest(&self, origin_node: impl Into<String>) -> AntiEntropyDigest {
        let full_range = self.range_summary(&RangeBounds::full());
        AntiEntropyDigest {
            origin_node: origin_node.into(),
            logical_tick: self.logical_tick,
            assertion_count: full_range.count,
            tombstone_count: self.tombstones.len(),
            root_fingerprint: full_range.fingerprint,
            tombstones_fingerprint: self.tombstones_fingerprint(),
            fences_fingerprint: self.fences_fingerprint(),
        }
    }

    /// Applies an anti-entropy delta: merges monotonic session fences and revocation tombstones
    /// FIRST, prunes any newly fenced local assertions, and then merges assertions
    /// deterministically.
    pub fn apply_anti_entropy_delta(
        &mut self,
        tombstones: Vec<RevocationTombstone>,
        facet_fences: Vec<((String, String), FacetSessionFence)>,
        peer_retracted_epochs: Vec<(String, u64)>,
        assertions: Vec<FederatedAssertion>,
    ) -> Result<AntiEntropyApplyReport, FederatedDataspaceError> {
        let mut report = AntiEntropyApplyReport::default();
        for (peer, retracted_through) in peer_retracted_epochs {
            let existing = self.peer_retracted_through_epoch.get(&peer).copied();
            if existing.is_none_or(|prev| retracted_through > prev) {
                self.peer_retracted_through_epoch.insert(peer, retracted_through);
                report.fences_advanced = report.fences_advanced.saturating_add(1);
            }
        }
        for (facet_key, remote_fence) in facet_fences {
            let current = self.facet_sessions.get(&facet_key).copied().unwrap_or_default();
            let merged = current.merge_watermark(remote_fence);
            if merged != current {
                self.facet_sessions.insert(facet_key, merged);
                report.fences_advanced = report.fences_advanced.saturating_add(1);
            }
        }
        let fenced_keys: Vec<FederatedAssertionKey> = self
            .assertions
            .iter()
            .filter(|(k, a)| self.is_assertion_fenced(k, a))
            .map(|(k, _)| k.clone())
            .collect();
        let mut pruned = Vec::with_capacity(fenced_keys.len());
        for key in fenced_keys {
            if let Some(removed) = self.assertions.remove(&key) {
                pruned.push(removed);
            }
        }
        report.stale_assertions_pruned = pruned.len();
        let mut prune_notes = self.notify_disappeared(&pruned, RetractionReason::PeerSessionDisconnected);
        let mut merge = self.merge_gossip(tombstones, assertions)?;
        prune_notes.append(&mut merge.notifications);
        merge.notifications = prune_notes;
        report.merge = merge;
        Ok(report)
    }

    fn is_assertion_fenced(&self, key: &FederatedAssertionKey, assertion: &FederatedAssertion) -> bool {
        if let Some(retracted_through) = self.peer_retracted_through_epoch(&key.origin_node)
            && assertion.lease_epoch <= retracted_through
        {
            return true;
        }
        if let Some(fence) = self.facet_session_fence(&key.origin_node, &key.facet_id)
            && fence.is_stale(assertion.lease_epoch)
        {
            return true;
        }
        false
    }

    fn tombstones_fingerprint(&self) -> String {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(self.tombstones.len() as u64).to_le_bytes());
        for tombstone in self.tombstones.values() {
            match &tombstone.subject {
                RevocationSubject::ValueRef(v) => {
                    append_len_str(&mut bytes, "value");
                    append_len_str(&mut bytes, v);
                }
                RevocationSubject::Capability(c) => {
                    append_len_str(&mut bytes, "cap");
                    append_len_str(&mut bytes, c);
                }
                RevocationSubject::PeerFacet { origin_node, facet_id } => {
                    append_len_str(&mut bytes, "facet");
                    append_len_str(&mut bytes, origin_node);
                    append_len_str(&mut bytes, facet_id);
                }
            }
            bytes.extend_from_slice(&tombstone.revocation_epoch.to_le_bytes());
        }
        molten_preserves_core::identity::domain_ref(TOMBSTONE_FINGERPRINT_DOMAIN, &bytes).into_string()
    }

    fn fences_fingerprint(&self) -> String {
        let peer_bytes: usize = self
            .peer_retracted_through_epoch
            .keys()
            .fold(8_usize, |acc, peer| acc.saturating_add(16).saturating_add(peer.len()));
        let session_bytes: usize = self.facet_sessions.keys().fold(8_usize, |acc, (peer, facet)| {
            acc.saturating_add(33).saturating_add(peer.len()).saturating_add(facet.len())
        });
        let mut bytes = Vec::with_capacity(peer_bytes.saturating_add(session_bytes));
        bytes.extend_from_slice(&(self.peer_retracted_through_epoch.len() as u64).to_le_bytes());
        for (peer, epoch) in &self.peer_retracted_through_epoch {
            append_len_str(&mut bytes, peer);
            bytes.extend_from_slice(&epoch.to_le_bytes());
        }
        bytes.extend_from_slice(&(self.facet_sessions.len() as u64).to_le_bytes());
        for ((peer, facet), fence) in &self.facet_sessions {
            append_len_str(&mut bytes, peer);
            append_len_str(&mut bytes, facet);
            bytes.extend_from_slice(&fence.active_generation.to_le_bytes());
            bytes.extend_from_slice(&fence.fenced_through_generation.unwrap_or(0).to_le_bytes());
            bytes.push(u8::from(fence.fenced_through_generation.is_some()));
        }
        molten_preserves_core::identity::domain_ref(FENCE_FINGERPRINT_DOMAIN, &bytes).into_string()
    }
}
