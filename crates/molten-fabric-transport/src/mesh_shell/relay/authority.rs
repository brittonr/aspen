//! Independent per-operation authority checks and `watch_addr()` hint sealing for
//! [`EncryptedSignedHintLookup`].

// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use iroh::Watcher;

use super::*;

/// Parameters for verifying independent per-operation authority on a live relayed/hinted
/// connection.
#[derive(Debug, Clone)]
pub struct PeerOperationCheck {
    pub expected_endpoint: iroh::EndpointId,
    pub is_zero_rtt: bool,
    pub peer_member_id: MemberId,
    pub peer_identity: PeerIdentityRefs,
}

/// Parameters for sealing a local `Endpoint`'s watched addresses into a per-scope encrypted hint.
#[derive(Debug, Clone)]
pub struct LocalHintSealRequest {
    pub publisher_member_id: MemberId,
    pub generation: MeshGeneration,
    pub nonce: [u8; HINT_NONCE_BYTES],
    pub issued_at_ms: TimestampMs,
    pub expires_at_ms: TimestampMs,
}

impl EncryptedSignedHintLookup {
    /// Independently verifies per-operation authority on a live QUIC connection:
    /// `Connection::remote_id()`, 0-RTT denial, active non-revoked membership, and UCAN/Basalt
    /// service authority.
    pub fn verify_peer_operation(
        &self,
        connection: &iroh::endpoint::Connection,
        verification: &PeerOperationCheck,
    ) -> Result<(), FrameError> {
        let guard = self.state.read().map_err(|_| FrameError::LockPoisoned("hint-resolver"))?;
        let remote_id = MeshEndpointId::new(&format!("iroh:{}", connection.remote_id())).map_err(FrameError::Pool)?;
        let expected_id =
            MeshEndpointId::new(&format!("iroh:{}", verification.expected_endpoint)).map_err(FrameError::Pool)?;
        let membership_status = if guard.revoked_members.contains(&verification.peer_member_id)
            || guard.registry.is_member_revoked(&verification.peer_member_id)
        {
            MembershipStatus::Revoked
        } else if guard.verified_peers.contains_key(&verification.expected_endpoint) {
            MembershipStatus::Active
        } else {
            MembershipStatus::Absent
        };
        let check = RelayOperationAuthorityCheck {
            connection_remote_id: remote_id,
            expected_member_endpoint: expected_id,
            zero_rtt: if verification.is_zero_rtt {
                ZeroRttPolicy::Attempted
            } else {
                ZeroRttPolicy::Denied
            },
            membership_status,
            peer_authority: verification.peer_identity.clone(),
        };
        verify_mesh_relay_operation_authority(&check).map_err(FrameError::Relay)?;
        debug_assert_eq!(connection.remote_id(), verification.expected_endpoint);
        debug_assert!(!verification.is_zero_rtt);
        Ok(())
    }

    /// Snapshots an `iroh::Endpoint`'s current address via `iroh::Watcher`
    /// (`endpoint.watch_addr()`) and seals a fresh per-scope encrypted `SignedAddressHint`.
    pub fn seal_current_endpoint_hint(
        &self,
        endpoint: &iroh::Endpoint,
        signer_secret: &iroh::SecretKey,
        scope_key: &ScopeSecretKey,
        request: &LocalHintSealRequest,
    ) -> Result<SealedAddressHint, FrameError> {
        let guard = self.state.read().map_err(|_| FrameError::LockPoisoned("hint-resolver"))?;
        let current_addr = endpoint.watch_addr().get();
        let bounded_addrs = codec::extract_admitted_hint_addrs(&current_addr, &guard.allowlist)?;
        let signer_endpoint_id =
            MeshEndpointId::new(&format!("iroh:{}", signer_secret.public())).map_err(FrameError::Pool)?;
        let hint = SignedAddressHint {
            profile_id: MESH_RELAY_PROFILE_ID.to_owned(),
            cluster_id: guard.cluster_id.clone(),
            member_id: request.publisher_member_id.clone(),
            membership_epoch: guard.current_epoch,
            generation: request.generation,
            allowed_recipient_scope: guard.recipient_scope.clone(),
            bounded_addrs,
            issued_at_ms: request.issued_at_ms,
            expires_at_ms: request.expires_at_ms,
            signer_endpoint_id,
        };
        let sealed = seal_signed_hint(signer_secret, scope_key, &hint, request.nonce)?;
        debug_assert!(!hint.bounded_addrs.is_empty());
        debug_assert_eq!(sealed.envelope.scope_key_id, *scope_key.key_id());
        Ok(sealed)
    }
}
