//! Imperative `FederatedDataspaceShell` wiring `molten-dataspace-core::federated`, Aspen-scoped
//! `/iroh-gossip/1`, Ed25519 signed digest anti-entropy, and C1 `EncryptedSignedHintLookup`.
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use super::hints::*;
use super::packet::*;
use super::rumor::*;

/// High-level output emitted when [`FederatedDataspaceShell`] processes a frame or lifecycle event.
#[derive(Debug, Clone)]
pub enum FederatedShellAction {
    Notifications(Vec<molten_dataspace_core::federated::FederatedNotification>),
    AntiEntropyReply {
        to_node: String,
        frame: Box<FederatedGossipFrame>,
    },
    AntiEntropyApplied(molten_dataspace_core::federated::AntiEntropyApplyReport),
}

/// Live federated dataspace shell combining pure `molten-dataspace-core` state, Aspen-scoped
/// `/iroh-gossip/1` (zero plaintext `PeerData`), and C1 per-recipient-scope encrypted rebind hints.
#[derive(Debug)]
pub struct FederatedDataspaceShell {
    pub(super) local_node_id: String,
    pub(super) signing_key: iroh::SecretKey,
    pub(super) state: molten_dataspace_core::federated::FederatedState,
    pub(super) gossip: AspenGossipDriver,
    pub(super) grants: std::collections::BTreeMap<String, molten_dataspace_core::federated::FederatedNamespaceGrant>,
    pub(super) peer_keys: std::collections::BTreeMap<String, iroh::PublicKey>,
    pub(super) hint_vault: Option<ScopedHintVault>,
}

/// Parameters for revoking a peer facet and broadcasting its monotonic tombstone over gossip.
pub struct PeerFacetRevocation<'a> {
    pub origin_node: &'a str,
    pub facet_id: &'a str,
    pub revocation_epoch: u64,
    pub capability_id: Option<String>,
    pub reason: &'a str,
}

impl FederatedDataspaceShell {
    pub fn new(
        local_node_id: impl Into<String>,
        signing_key: iroh::SecretKey,
        interest_policy: molten_dataspace_core::federated::FederatedInterestPolicy,
    ) -> Self {
        let local_node_id = local_node_id.into();
        let peer_key = peer_key_for_node(&local_node_id);
        let mut peer_keys = std::collections::BTreeMap::new();
        peer_keys.insert(local_node_id.clone(), signing_key.public());
        Self {
            local_node_id,
            signing_key,
            state: molten_dataspace_core::federated::FederatedState::with_interest_policy(interest_policy),
            gossip: AspenGossipDriver::new(peer_key),
            grants: std::collections::BTreeMap::new(),
            peer_keys,
            hint_vault: None,
        }
    }

    pub fn local_node_id(&self) -> &str {
        &self.local_node_id
    }

    pub fn public_key(&self) -> iroh::PublicKey {
        self.signing_key.public()
    }

    pub fn state(&self) -> &molten_dataspace_core::federated::FederatedState {
        &self.state
    }

    pub fn gossip(&self) -> &AspenGossipDriver {
        &self.gossip
    }

    pub fn gossip_mut(&mut self) -> &mut AspenGossipDriver {
        &mut self.gossip
    }

    pub fn attach_hint_vault(&mut self, vault: ScopedHintVault) {
        self.hint_vault = Some(vault);
    }

    pub fn hint_vault(&self) -> Option<&ScopedHintVault> {
        self.hint_vault.as_ref()
    }

    pub fn register_peer_key(&mut self, peer_node: impl Into<String>, public_key: iroh::PublicKey) {
        self.peer_keys.insert(peer_node.into(), public_key);
    }

    pub fn admit_peer_grant(&mut self, grant: molten_dataspace_core::federated::FederatedNamespaceGrant) {
        self.grants.insert(grant.peer_node.clone(), grant);
    }

    /// Capability-checked Preserves record-pattern subscription. Fails closed before mutating state
    /// if the peer lacks a grant, is outside namespace scope, or exceeds pattern/quota bounds.
    pub fn subscribe_authorized(
        &mut self,
        observer: molten_dataspace_core::federated::FederatedObserver,
    ) -> Result<Vec<molten_dataspace_core::federated::FederatedNotification>, FederatedShellError> {
        let grant = self
            .grants
            .get(&observer.observer_node)
            .ok_or_else(|| FederatedShellError::MissingPeerGrant {
                peer_node: observer.observer_node.clone(),
            })?
            .clone();
        Ok(self.state.apply_observe_authorized(&grant, observer)?)
    }

    /// Asserts a local fact (capability-checked) and broadcasts it over Aspen-scoped
    /// `/iroh-gossip/1`.
    pub fn assert_and_broadcast(
        &mut self,
        assertion: molten_dataspace_core::federated::FederatedAssertion,
        now: std::time::Instant,
    ) -> Result<
        (Vec<molten_dataspace_core::federated::FederatedNotification>, Vec<GossipOutboundAction>),
        FederatedShellError,
    > {
        let grant = self
            .grants
            .get(&assertion.origin_node)
            .ok_or_else(|| FederatedShellError::MissingPeerGrant {
                peer_node: assertion.origin_node.clone(),
            })?
            .clone();
        let wire = WireAssertion::from_core(&assertion);
        let notifications = self.state.apply_assert_authorized(&grant, assertion)?;
        let gossip_actions = self.gossip.broadcast_frame(&FederatedGossipFrame::Assert(wire), now)?;
        Ok((notifications, gossip_actions))
    }

    /// Atomically retracts every assertion owned by `(origin_node, facet_id)` in one deterministic
    /// `RuntimeTurnCause::Cleanup` turn, leaving sibling facets intact.
    pub fn cleanup_facet(
        &mut self,
        input: molten_dataspace_core::federated::FacetCleanupInput,
    ) -> Result<molten_dataspace_core::federated::FacetCleanupReport, FederatedShellError> {
        Ok(self.state.apply_facet_cleanup(input)?)
    }

    /// Revokes a peer facet and capability grant atomically, removing the peer's active grant,
    /// installing monotonic tombstones, and broadcasting the revocation frame over gossip.
    pub fn revoke_peer_facet_and_broadcast(
        &mut self,
        revocation: PeerFacetRevocation<'_>,
        now: std::time::Instant,
    ) -> Result<(molten_dataspace_core::federated::FacetCleanupReport, Vec<GossipOutboundAction>), FederatedShellError>
    {
        let PeerFacetRevocation {
            origin_node,
            facet_id,
            revocation_epoch,
            capability_id,
            reason,
        } = revocation;
        self.grants.remove(origin_node);
        let tick = self.state.logical_tick();
        let report =
            self.state
                .apply_facet_cleanup(molten_dataspace_core::federated::FacetCleanupInput::AuthorityRevoked {
                    origin_node: origin_node.to_owned(),
                    facet_id: facet_id.to_owned(),
                    revocation_epoch,
                    capability_id: capability_id.clone(),
                    revoked_by_node: self.local_node_id.clone(),
                    revoked_at_tick: tick,
                    reason: reason.to_owned(),
                })?;
        const MAX_GOSSIP_BATCH_ACTIONS: usize = 4_096;
        let mut gossip_actions = Vec::with_capacity(self.state.tombstones().len());
        for tombstone in self.state.tombstones().values() {
            let is_subject_match = match &tombstone.subject {
                molten_dataspace_core::federated::RevocationSubject::PeerFacet {
                    origin_node: peer,
                    facet_id: facet,
                } => peer == origin_node && facet == facet_id,
                molten_dataspace_core::federated::RevocationSubject::Capability(cap) => {
                    capability_id.as_deref() == Some(cap.as_str())
                }
                molten_dataspace_core::federated::RevocationSubject::ValueRef(_) => false,
            };
            if is_subject_match {
                let frame = FederatedGossipFrame::Revoke(WireTombstone::from_core(tombstone));
                for action in self.gossip.broadcast_frame(&frame, now)? {
                    if gossip_actions.len() >= MAX_GOSSIP_BATCH_ACTIONS {
                        break;
                    }
                    gossip_actions.push(action);
                }
            }
        }
        debug_assert!(!self.grants.contains_key(origin_node));
        debug_assert!(gossip_actions.len() <= MAX_GOSSIP_BATCH_ACTIONS);
        Ok((report, gossip_actions))
    }

    /// Executes a reconnect-before-expiry session handoff on `(origin_node, facet_id)`, fencing
    /// old-generation frames and broadcasting replacement assertions.
    pub fn reconnect_facet_before_expiry(
        &mut self,
        facet: molten_dataspace_core::federated::FederatedFacetRef<'_>,
        new_generation: u64,
        replacements: Vec<molten_dataspace_core::federated::FederatedAssertion>,
        now: std::time::Instant,
    ) -> Result<(molten_dataspace_core::federated::FacetHandoffReport, Vec<GossipOutboundAction>), FederatedShellError>
    {
        let grant = self
            .grants
            .get(facet.origin_node)
            .ok_or_else(|| FederatedShellError::MissingPeerGrant {
                peer_node: facet.origin_node.to_owned(),
            })?
            .clone();
        for candidate in &replacements {
            molten_dataspace_core::federated::admit_assertion_against_grant(
                &grant,
                candidate,
                self.state.logical_tick(),
            )?;
        }
        let wire_items: Vec<WireAssertion> = replacements.iter().map(WireAssertion::from_core).collect();
        let report = self.state.handoff_facet_session(facet, new_generation, replacements)?;
        const MAX_GOSSIP_BATCH_ACTIONS: usize = 4_096;
        let mut gossip_actions = Vec::with_capacity(wire_items.len());
        for wire in wire_items {
            for action in self.gossip.broadcast_frame(&FederatedGossipFrame::Assert(wire), now)? {
                if gossip_actions.len() >= MAX_GOSSIP_BATCH_ACTIONS {
                    break;
                }
                gossip_actions.push(action);
            }
        }
        debug_assert!(gossip_actions.len() <= MAX_GOSSIP_BATCH_ACTIONS);
        debug_assert!(self.grants.contains_key(facet.origin_node));
        Ok((report, gossip_actions))
    }

    /// Handles a local IP/relay rebind strictly through C1's per-recipient-scope
    /// `EncryptedSignedHintLookup` vault — NEVER publishing plaintext addresses into
    /// `/iroh-gossip/1`.
    pub fn rebind_local_address(
        &mut self,
        request: RebindHintRequest<'_>,
    ) -> Result<ScopedRebindHint, FederatedShellError> {
        let vault = self
            .hint_vault
            .as_mut()
            .ok_or_else(|| FederatedShellError::HintScopeDenied("no C1 ScopedHintVault attached".into()))?;
        vault.seal_rebind_hint(&self.signing_key, request)
    }
}
