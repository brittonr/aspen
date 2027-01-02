//! Live `content_replication::ContentPort` querying handle-rooted durable peer stores directly.

// r[impl molten.content_replication.live_pooled_mesh_transfer]

use super::super::*;

/// Live `content_replication::ContentPort` querying handle-rooted durable peer stores directly.
pub struct PooledStorePort {
    peers: std::collections::BTreeMap<String, super::classification::PooledPeerBinding>,
}

impl PooledStorePort {
    /// Construct a live content port over authenticated peer durable stores.
    #[must_use]
    pub fn new(peers: Vec<super::classification::PooledPeerBinding>) -> Self {
        Self {
            peers: peers.into_iter().map(|peer| (peer.peer_id.clone(), peer)).collect(),
        }
    }
}

impl ContentPort for PooledStorePort {
    fn inventory(
        &mut self,
        manifest: &molten_core::content_replication::Manifest,
    ) -> crate::failures::Result<molten_core::content_replication::Inventory> {
        let max_replicas =
            molten_core::content_replication::MAX_CONTENTS.saturating_mul(molten_core::content_replication::MAX_PEERS);
        let bound = manifest.contents.len().saturating_mul(self.peers.len()).min(max_replicas);
        let mut replicas = Vec::with_capacity(bound);
        for rule in &manifest.contents {
            for peer in self.peers.values() {
                if peer.store.contains_verified(&rule.content_ref)? {
                    let bytes = peer.store.get_verified(&rule.content_ref, Some(rule.encoded_bytes))?;
                    if u64::try_from(bytes.len()).ok() == Some(rule.encoded_bytes) {
                        if replicas.len() >= max_replicas {
                            return Err(crate::failures::Failure::invalid_harness(
                                "live mesh inventory exceeds replica capacity bound",
                            ));
                        }
                        replicas.push(molten_core::content_replication::Replica {
                            content_ref: rule.content_ref.clone(),
                            peer_id: peer.peer_id.clone(),
                            fault_domain: peer.fault_domain.clone(),
                            generation: manifest.generation,
                            membership_epoch: manifest.membership_epoch,
                            placement_epoch: manifest.placement_epoch,
                            present: true,
                            identity_verified: true,
                            pinned: true,
                            protected: rule.protected,
                            manifest_ref: rule.manifest_ref.clone(),
                            cleanup_clearance_ref: None,
                        });
                    }
                }
            }
        }
        debug_assert!(replicas.len() <= max_replicas);
        debug_assert!(replicas.iter().all(|replica| replica.present && replica.identity_verified));
        Ok(molten_core::content_replication::Inventory { replicas })
    }

    fn verify(
        &mut self,
        action: &molten_core::content_replication::Action,
        envelope: &TransferEnvelope,
    ) -> crate::failures::Result<VerificationObservation> {
        let peer = self.peers.get(&action.target_peer).ok_or_else(|| {
            crate::failures::Failure::invalid_harness(format!(
                "live mesh content verify missing target peer {}",
                action.target_peer
            ))
        })?;
        let verified_bytes = peer.store.get_verified(&action.content_ref, Some(action.encoded_bytes))?;
        let actual_ref = crate::codec::content_ref_from_bytes(&verified_bytes);
        let is_verified =
            actual_ref == action.content_ref && u64::try_from(verified_bytes.len()).ok() == Some(action.encoded_bytes);
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"onixresearch.molten.content-replication.live-verify.v1\0");
        hasher.update(action.operation_id.as_bytes());
        hasher.update(action.content_ref.as_bytes());
        hasher.update(envelope.transfer_ref.as_bytes());
        let verification_ref = crate::codec::content_ref_from_blake3_hash(hasher.finalize());
        debug_assert!(!verification_ref.is_empty());
        debug_assert!(!actual_ref.is_empty());
        Ok(VerificationObservation {
            verification_ref,
            operation_id: action.operation_id.clone(),
            replica: molten_core::content_replication::Replica {
                content_ref: action.content_ref.clone(),
                peer_id: action.target_peer.clone(),
                fault_domain: action.fault_domain.clone(),
                generation: envelope.generation,
                membership_epoch: envelope.membership_epoch,
                placement_epoch: envelope.placement_epoch,
                present: is_verified,
                identity_verified: is_verified,
                pinned: true,
                protected: envelope.protected,
                manifest_ref: envelope.manifest_ref.clone(),
                cleanup_clearance_ref: None,
            },
            identity_verified: is_verified,
            authorization_admitted: is_verified,
        })
    }

    fn cleanup(
        &mut self,
        _action: &molten_core::content_replication::Action,
        _admission: &CleanupObservation,
    ) -> crate::failures::Result<String> {
        Err(crate::failures::Failure::invalid_harness(
            "live mesh transfer content port does not execute destructive cleanup",
        ))
    }
}
