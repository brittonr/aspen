//! Session UCAN delegation, fail-closed verification, revocation, and cluster upgrade handoff for
//! [`super::LocalPersonalInstance`].

impl super::LocalPersonalInstance {
    /// Delegate a short-lived session UCAN credential to a local Unix socket
    /// peer after reading and verifying kernel `SO_PEERCRED`.
    #[cfg(unix)]
    pub fn delegate_unix_peer(
        &mut self,
        stream: &std::os::unix::net::UnixStream,
        requirement: &molten_core::fabric::FabricPortRequirement,
        scopes: &[String],
    ) -> crate::error::Result<super::SessionUcanDelegation> {
        let cred = stream.peer_cred().map_err(|error| {
            crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                format!("SO_PEERCRED lookup failed: {error}"),
            )
        })?;
        self.delegate_for_uid(cred.uid, requirement, scopes)
    }

    /// Delegate a short-lived session UCAN credential for an already-observed
    /// kernel peer UID (`SO_PEERCRED`). Fails closed if `peer_uid != owner_uid`,
    /// scopes are empty/excessive, or the requested port violates
    /// `fabric-port-descriptor-v1` admission rules.
    pub fn delegate_for_uid(
        &mut self,
        peer_uid: u32,
        requirement: &molten_core::fabric::FabricPortRequirement,
        scopes: &[String],
    ) -> crate::error::Result<super::SessionUcanDelegation> {
        if peer_uid != self.owner_uid {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                format!("SO_PEERCRED UID {peer_uid} does not match local personal node owner UID {}", self.owner_uid),
            ));
        }
        let normalized_scopes = super::storage::normalize_scopes(scopes)?;
        let binding =
            molten_core::fabric::resolve_fabric_port_binding(&self.port_registry, requirement).map_err(|issues| {
                crate::error::Failure::invalid_harness(format!("fabric-port-descriptor-v1 binding refused: {issues:?}"))
            })?;

        let issued_at_tick = self.advance_tick()?;
        let expires_at_tick = issued_at_tick
            .checked_add(self.session_ttl_ticks)
            .ok_or_else(|| crate::error::Failure::invalid_harness("session UCAN expiry tick overflow"))?;
        let session_nonce = self.next_session_nonce;
        self.next_session_nonce = self
            .next_session_nonce
            .checked_add(1)
            .ok_or_else(|| crate::error::Failure::invalid_harness("session nonce overflow"))?;

        let token_ref = super::storage::compute_session_token_ref(&super::storage::SessionTokenInput {
            secret: &self.trust_root_secret,
            node_id: &self.node_id,
            bound_uid: peer_uid,
            binding: &binding,
            scopes: &normalized_scopes,
            issued_at_tick,
            expires_at_tick,
            session_nonce,
        })?;

        debug_assert_eq!(peer_uid, self.owner_uid);
        debug_assert!(expires_at_tick > issued_at_tick);
        Ok(super::SessionUcanDelegation {
            token_ref,
            trust_root_ref: self.trust_root_ref.clone(),
            node_id: self.node_id.clone(),
            bound_uid: peer_uid,
            binding,
            scopes: normalized_scopes,
            issued_at_tick,
            expires_at_tick,
            session_nonce,
        })
    }

    /// Verify a presented [`super::SessionUcanDelegation`] fail-closed against the
    /// current logical tick, `SO_PEERCRED` peer UID, revocation set, and local
    /// `0600` trust root MAC.
    pub fn verify_session(&self, delegation: &super::SessionUcanDelegation, peer_uid: u32) -> crate::error::Result<()> {
        if delegation.trust_root_ref != self.trust_root_ref || delegation.node_id != self.node_id {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                "session UCAN trust root or node id mismatch",
            ));
        }
        if delegation.bound_uid != peer_uid || peer_uid != self.owner_uid {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                format!("session UCAN UID mismatch: bound {}, peer {peer_uid}", delegation.bound_uid),
            ));
        }
        if self.revoked_tokens.contains(&delegation.token_ref) {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                "session UCAN credential has been revoked",
            ));
        }
        if self.logical_tick < delegation.issued_at_tick || self.logical_tick >= delegation.expires_at_tick {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                format!(
                    "session UCAN expired or not yet valid at logical tick {} (valid {}..{})",
                    self.logical_tick, delegation.issued_at_tick, delegation.expires_at_tick
                ),
            ));
        }
        let expected = super::storage::compute_session_token_ref(&super::storage::SessionTokenInput {
            secret: &self.trust_root_secret,
            node_id: &self.node_id,
            bound_uid: delegation.bound_uid,
            binding: &delegation.binding,
            scopes: &delegation.scopes,
            issued_at_tick: delegation.issued_at_tick,
            expires_at_tick: delegation.expires_at_tick,
            session_nonce: delegation.session_nonce,
        })?;
        if expected != delegation.token_ref {
            return Err(crate::error::Failure::classified(
                crate::error::FailureClass::CapabilityUnavailable,
                "session UCAN token verification failed",
            ));
        }
        debug_assert_eq!(expected, delegation.token_ref);
        debug_assert_eq!(peer_uid, self.owner_uid);
        Ok(())
    }

    /// Revoke a previously delegated session UCAN token immediately.
    pub fn revoke_session(&mut self, token_ref: &str) {
        self.revoked_tokens.insert(token_ref.to_owned());
    }

    /// Emit a canonical upgrade handoff binding this node's exact admitted
    /// `fabric-port-descriptor-v1` contracts to an operator-signed cluster
    /// `service-host-trust` reference.
    pub fn export_cluster_upgrade_handoff(
        &self,
        cluster_trust_ref: &str,
    ) -> crate::error::Result<super::ClusterUpgradeHandoff> {
        if !molten_core::protocol_oracle::is_content_ref(cluster_trust_ref) {
            return Err(crate::error::Failure::invalid_harness("cluster_trust_ref must be a canonical blake3 ref"));
        }
        let descriptors = self.port_registry.descriptors().to_vec();
        let mut payload = super::storage::FramedPayload::new();
        payload.push_field(self.node_id.as_bytes())?;
        payload.push_field(self.trust_root_ref.as_bytes())?;
        payload.push_field(cluster_trust_ref.as_bytes())?;
        payload.push_raw(&self.logical_tick.to_be_bytes());
        for descriptor in &descriptors {
            payload.push_field(descriptor.port_id.as_bytes())?;
            payload.push_field(descriptor.version.as_bytes())?;
            payload.push_field(descriptor.implementation_profile.as_bytes())?;
        }
        let handoff_ref =
            molten_core::protocol_oracle::domain_ref(super::types::UPGRADE_HANDOFF_DOMAIN, payload.as_bytes());
        debug_assert!(!handoff_ref.is_empty());
        debug_assert!(molten_core::protocol_oracle::is_content_ref(cluster_trust_ref));
        Ok(super::ClusterUpgradeHandoff {
            handoff_ref,
            node_id: self.node_id.clone(),
            prior_local_trust_root_ref: self.trust_root_ref.clone(),
            cluster_trust_ref: cluster_trust_ref.to_owned(),
            logical_tick: self.logical_tick,
            descriptors,
        })
    }
}
