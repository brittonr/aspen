//! Anti-entropy frame handling (Ed25519 signed digest verification, range bisection, and
//! tombstone-first catch-up delta application) for [`super::FederatedDataspaceShell`].
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use super::align::*;
use super::driver::*;
use super::packet::*;

impl FederatedDataspaceShell {
    /// Builds an Ed25519-signed [`FederatedGossipFrame::Digest`] summarizing this replica's state.
    pub fn signed_digest_frame(&self) -> FederatedGossipFrame {
        let digest = self.state.anti_entropy_digest(&self.local_node_id);
        let signed = sign_digest(&self.signing_key, digest);
        FederatedGossipFrame::Digest(WireSignedDigest::from_core(&signed))
    }

    /// Processes an inbound decoded [`FederatedGossipFrame`] (enforcing grants, fences, signatures,
    /// and tombstone-first anti-entropy catch-up).
    pub fn handle_frame(
        &mut self,
        frame: FederatedGossipFrame,
    ) -> Result<Vec<FederatedShellAction>, FederatedShellError> {
        match frame {
            FederatedGossipFrame::Assert(wire) => {
                let assertion = wire.into_core()?;
                let grant = self
                    .grants
                    .get(&assertion.origin_node)
                    .ok_or_else(|| FederatedShellError::MissingPeerGrant {
                        peer_node: assertion.origin_node.clone(),
                    })?
                    .clone();
                let notes = self.state.apply_assert_authorized(&grant, assertion)?;
                Ok(vec![FederatedShellAction::Notifications(notes)])
            }
            FederatedGossipFrame::Retract {
                origin_node,
                facet_id,
                value_canonical_bytes,
            } => {
                let packed = molten_preserves_core::reader::decode_canonical(
                    &value_canonical_bytes,
                    &FEDERATED_VALUE_DECODE_LIMITS,
                )
                .map_err(|err| FederatedShellError::FrameCodec(format!("{err}")))?;
                let value = molten_dataspace_core::datum::RuntimeValue::new(packed);
                let notes = self.state.apply_retract(
                    molten_dataspace_core::federated::FederatedFacetRef {
                        origin_node: &origin_node,
                        facet_id: &facet_id,
                    },
                    &value,
                )?;
                Ok(vec![FederatedShellAction::Notifications(notes)])
            }
            FederatedGossipFrame::Revoke(wire) => {
                let tombstone = wire.into_core()?;
                let notes = self.state.apply_revocation(tombstone)?;
                Ok(vec![FederatedShellAction::Notifications(notes)])
            }
            FederatedGossipFrame::Digest(wire_signed) => self.handle_signed_digest(wire_signed),
            FederatedGossipFrame::RangeProbe {
                sender_node,
                summary,
                depth,
            } => self.handle_range_probe(&sender_node, *summary, depth),
            FederatedGossipFrame::RangeSplit {
                sender_node,
                left,
                right,
                depth,
            } => Ok(self.handle_range_split(sender_node, *left, *right, depth)),
            FederatedGossipFrame::RangeDelta {
                tombstones,
                facet_fences,
                peer_retracted_epochs,
                assertions,
                ..
            } => self.handle_range_delta(tombstones, facet_fences, peer_retracted_epochs, assertions),
        }
    }

    fn handle_range_split(
        &self,
        sender_node: String,
        left: WireRangeSummary,
        right: WireRangeSummary,
        depth: usize,
    ) -> Vec<FederatedShellAction> {
        let next_depth = depth.saturating_add(1);
        let left_local = WireRangeSummary::from_core(&self.state.range_summary(&left.into_core().bounds));
        let right_local = WireRangeSummary::from_core(&self.state.range_summary(&right.into_core().bounds));
        debug_assert!(next_depth >= depth);
        debug_assert!(!self.local_node_id.is_empty());
        vec![
            FederatedShellAction::AntiEntropyReply {
                to_node: sender_node.clone(),
                frame: Box::new(FederatedGossipFrame::RangeProbe {
                    sender_node: self.local_node_id.clone(),
                    summary: Box::new(left_local),
                    depth: next_depth,
                }),
            },
            FederatedShellAction::AntiEntropyReply {
                to_node: sender_node,
                frame: Box::new(FederatedGossipFrame::RangeProbe {
                    sender_node: self.local_node_id.clone(),
                    summary: Box::new(right_local),
                    depth: next_depth,
                }),
            },
        ]
    }

    fn handle_signed_digest(
        &self,
        wire_signed: WireSignedDigest,
    ) -> Result<Vec<FederatedShellAction>, FederatedShellError> {
        let signed = wire_signed.into_core();
        let peer_key =
            self.peer_keys.get(&signed.digest.origin_node).ok_or_else(|| FederatedShellError::UnknownPeerKey {
                peer_node: signed.digest.origin_node.clone(),
            })?;
        verify_signed_digest(&signed, peer_key)?;
        let local_digest = self.state.anti_entropy_digest(&self.local_node_id);
        if local_digest.root_fingerprint == signed.digest.root_fingerprint
            && local_digest.tombstones_fingerprint == signed.digest.tombstones_fingerprint
            && local_digest.fences_fingerprint == signed.digest.fences_fingerprint
        {
            return Ok(Vec::new());
        }
        let full_summary = WireRangeSummary::from_core(
            &self.state.range_summary(&molten_dataspace_core::federated::RangeBounds::full()),
        );
        debug_assert!(!self.local_node_id.is_empty());
        debug_assert!(!signed.digest.origin_node.is_empty());
        Ok(vec![FederatedShellAction::AntiEntropyReply {
            to_node: signed.digest.origin_node,
            frame: Box::new(FederatedGossipFrame::RangeProbe {
                sender_node: self.local_node_id.clone(),
                summary: Box::new(full_summary),
                depth: 0,
            }),
        }])
    }

    fn handle_range_probe(
        &self,
        sender_node: &str,
        remote: WireRangeSummary,
        depth: usize,
    ) -> Result<Vec<FederatedShellAction>, FederatedShellError> {
        let depth_u32 = u32::try_from(depth).map_err(|_| {
            molten_dataspace_core::federated::FederatedError::ReconcileDepthExceeded {
                max_depth: molten_dataspace_core::federated::MAX_RECONCILE_DEPTH,
            }
        })?;
        debug_assert_eq!(usize::try_from(depth_u32), Ok(depth));
        debug_assert!(!self.local_node_id.is_empty());
        match self.state.reconcile_range_probe(&remote.into_core(), depth_u32)? {
            molten_dataspace_core::federated::RangeDiffAction::InSync => Ok(Vec::new()),
            molten_dataspace_core::federated::RangeDiffAction::Split { left, right } => {
                Ok(vec![FederatedShellAction::AntiEntropyReply {
                    to_node: sender_node.to_owned(),
                    frame: Box::new(FederatedGossipFrame::RangeSplit {
                        sender_node: self.local_node_id.clone(),
                        left: Box::new(WireRangeSummary::from_core(&left)),
                        right: Box::new(WireRangeSummary::from_core(&right)),
                        depth,
                    }),
                }])
            }
            molten_dataspace_core::federated::RangeDiffAction::TransferItems {
                assertions,
                tombstones,
                facet_fences,
                peer_retracted_epochs,
                ..
            } => Ok(vec![FederatedShellAction::AntiEntropyReply {
                to_node: sender_node.to_owned(),
                frame: Box::new(FederatedGossipFrame::RangeDelta {
                    sender_node: self.local_node_id.clone(),
                    tombstones: tombstones.iter().map(WireTombstone::from_core).collect(),
                    facet_fences: facet_fences.into_iter().map(|(k, f)| fence_to_wire(&k, f)).collect(),
                    peer_retracted_epochs,
                    assertions: assertions.iter().map(WireAssertion::from_core).collect(),
                }),
            }]),
        }
    }

    fn handle_range_delta(
        &mut self,
        wire_tombstones: Vec<WireTombstone>,
        wire_fences: Vec<WireFacetFence>,
        peer_retracted_epochs: Vec<(String, u64)>,
        wire_assertions: Vec<WireAssertion>,
    ) -> Result<Vec<FederatedShellAction>, FederatedShellError> {
        let mut tombstones: Vec<molten_dataspace_core::federated::RevocationTombstone> =
            Vec::with_capacity(wire_tombstones.len());
        for tomb in wire_tombstones {
            tombstones.push(tomb.into_core()?);
        }
        let fences = wire_fences.into_iter().map(fence_from_wire).collect();
        let wire_assertion_count = wire_assertions.len();
        let mut authorized_assertions = Vec::with_capacity(wire_assertion_count);
        for wire in wire_assertions {
            let assertion = wire.into_core()?;
            if let Some(grant) = self.grants.get(&assertion.origin_node)
                && molten_dataspace_core::federated::admit_assertion_against_grant(
                    grant,
                    &assertion,
                    self.state.logical_tick(),
                )
                .is_ok()
            {
                authorized_assertions.push(assertion);
            }
        }
        debug_assert!(authorized_assertions.len() <= wire_assertion_count);
        let applied =
            self.state
                .apply_anti_entropy_delta(tombstones, fences, peer_retracted_epochs, authorized_assertions)?;
        debug_assert!(!self.local_node_id.is_empty());
        Ok(vec![FederatedShellAction::AntiEntropyApplied(applied)])
    }
}
