//! C1 per-recipient-scope `EncryptedSignedHintLookup` bridge and wire-byte plaintext address leak
//! auditor for [`super::FederatedDataspaceShell`].
//!
//! Fresh IP addresses and relay URLs produced during an IP rebind are sealed ONLY inside a
//! scope-encrypted C1 [`EncryptedHintEnvelope`] authorized via [`ScopeKeyRegistry`] and NEVER
//! injected into `/iroh-gossip/1` `PeerData`.
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use super::packet::*;

const HINT_STREAM_CIPHER_DOMAIN: &str = "molten.federated_dataspace.scoped_hint_cipher.v1";

/// Input specification for sealing a fresh scope-bound address rebind hint.
#[derive(Debug, Clone)]
pub struct RebindHintRequest<'a> {
    pub member_id: &'a str,
    pub allowed_scope: &'a str,
    pub new_addr: std::net::SocketAddr,
    pub relay_url: Option<&'a str>,
    pub generation: u64,
    pub issued_at_ms: u64,
    pub expires_at_ms: u64,
    pub nonce: [u8; molten_core::fabric_transport::mesh_relay::HINT_NONCE_BYTES],
}

/// One sealed rebind hint produced strictly for `allowed_recipient_scope` outside gossip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedRebindHint {
    pub envelope: molten_core::fabric_transport::mesh_relay::EncryptedHintEnvelope,
    pub ciphertext: Vec<u8>,
    pub signature: Vec<u8>,
}

/// Audit report verifying zero plaintext IP or relay URL leakage across observed gossip wire bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressLeakAudit {
    pub packets_inspected: usize,
    pub total_bytes_inspected: usize,
    pub leaked_markers: Vec<String>,
}

impl AddressLeakAudit {
    pub fn is_clean(&self) -> bool {
        self.leaked_markers.is_empty()
    }
}

/// Scans serialized `/iroh-gossip/1` wire messages for any occurrence of forbidden plaintext IP
/// addresses, ports, or relay URLs.
pub fn audit_wire_bytes_for_plaintext_leak(wire_packets: &[Vec<u8>], forbidden_markers: &[&str]) -> AddressLeakAudit {
    let mut found_markers = Vec::with_capacity(forbidden_markers.len());
    let mut total_bytes_inspected = 0usize;
    for packet in wire_packets {
        total_bytes_inspected = total_bytes_inspected.saturating_add(packet.len());
        for &marker in forbidden_markers {
            if !marker.is_empty()
                && packet.windows(marker.len()).any(|window| window == marker.as_bytes())
                && !found_markers.contains(&marker)
            {
                found_markers.push(marker);
            }
        }
    }
    debug_assert!(found_markers.len() <= forbidden_markers.len());
    debug_assert!(wire_packets.first().is_none_or(|packet| total_bytes_inspected >= packet.len()));
    AddressLeakAudit {
        packets_inspected: wire_packets.len(),
        total_bytes_inspected,
        leaked_markers: found_markers.into_iter().map(str::to_owned).collect(),
    }
}

/// Holds C1's [`ScopeKeyRegistry`] and per-scope secret key material so IP rebinds are published
/// exclusively as scope-encrypted hints rather than gossip `PeerData`.
#[derive(Debug, Clone)]
pub struct ScopedHintVault {
    registry: molten_core::fabric_transport::mesh_relay::ScopeKeyRegistry,
    scope_secrets: std::collections::BTreeMap<molten_core::fabric_transport::mesh_relay::ScopeKeyId, [u8; 32]>,
    published_hints: Vec<ScopedRebindHint>,
}

impl ScopedHintVault {
    pub fn new(registry: molten_core::fabric_transport::mesh_relay::ScopeKeyRegistry) -> Self {
        Self {
            registry,
            scope_secrets: std::collections::BTreeMap::new(),
            published_hints: Vec::new(),
        }
    }

    pub fn registry(&self) -> &molten_core::fabric_transport::mesh_relay::ScopeKeyRegistry {
        &self.registry
    }

    pub fn published_hints(&self) -> &[ScopedRebindHint] {
        &self.published_hints
    }

    /// Registers out-of-band symmetric key material for a provisioned `ScopeKeyId`.
    pub fn install_scope_secret(
        &mut self,
        key_id: molten_core::fabric_transport::mesh_relay::ScopeKeyId,
        secret: [u8; 32],
    ) {
        self.scope_secrets.insert(key_id, secret);
    }

    /// Replaces the registry after an authorized key rotation / revocation.
    pub fn update_registry(&mut self, registry: molten_core::fabric_transport::mesh_relay::ScopeKeyRegistry) {
        self.registry = registry;
    }

    /// Seals a fresh IP/relay rebind hint strictly under `allowed_recipient_scope`'s active C1 key.
    pub fn seal_rebind_hint(
        &mut self,
        signer_key: &iroh::SecretKey,
        request: RebindHintRequest<'_>,
    ) -> Result<ScopedRebindHint, FederatedShellError> {
        let RebindHintRequest {
            member_id,
            allowed_scope,
            new_addr,
            relay_url,
            generation,
            issued_at_ms,
            expires_at_ms,
            nonce,
        } = request;
        let scope_id = molten_core::fabric_transport::mesh_relay::RecipientScopeId::new(allowed_scope)
            .map_err(|err| FederatedShellError::HintScopeDenied(format!("{err:?}")))?;
        let active = self
            .registry
            .active_keys
            .get(&scope_id)
            .ok_or_else(|| FederatedShellError::HintScopeDenied(format!("unknown scope `{allowed_scope}`")))?
            .clone();
        let secret = self
            .scope_secrets
            .get(&active.key_id)
            .copied()
            .ok_or_else(|| FederatedShellError::HintScopeDenied("missing scope secret material".into()))?;

        let mut bounded_addrs = vec![molten_core::fabric_transport::mesh_relay::HintAddress::DirectSocket(
            new_addr,
        )];
        if let Some(raw_url) = relay_url {
            let parsed = molten_core::fabric_transport::mesh_relay::OperatorRelayUrl::parse(raw_url)
                .map_err(|err| FederatedShellError::HintScopeDenied(format!("{err:?}")))?;
            bounded_addrs.push(molten_core::fabric_transport::mesh_relay::HintAddress::AllowlistedRelay(parsed));
        }

        let hint = molten_core::fabric_transport::mesh_relay::SignedAddressHint {
            profile_id: molten_core::fabric_transport::mesh_relay::MESH_RELAY_PROFILE_ID.to_owned(),
            cluster_id: self.registry.cluster_id.clone(),
            member_id: molten_core::fabric_transport::mesh_relay::MemberId::new(member_id)
                .map_err(|err| FederatedShellError::HintScopeDenied(format!("{err:?}")))?,
            membership_epoch: active.membership_epoch,
            generation: molten_core::fabric_transport::MeshGeneration::new(generation)
                .map_err(|err| FederatedShellError::HintScopeDenied(format!("{err:?}")))?,
            allowed_recipient_scope: scope_id.clone(),
            bounded_addrs,
            issued_at_ms: molten_core::fabric_transport::mesh_relay::TimestampMs::new(issued_at_ms),
            expires_at_ms: molten_core::fabric_transport::mesh_relay::TimestampMs::new(expires_at_ms),
            signer_endpoint_id: molten_core::fabric_transport::MeshEndpointId::new(&signer_key.public().to_string())
                .map_err(|err| FederatedShellError::HintScopeDenied(format!("{err:?}")))?,
        };
        let signing_digest = molten_core::fabric_transport::mesh_relay::hint_signing_digest(&hint);
        let signature = signer_key.sign(signing_digest.as_bytes()).to_bytes().to_vec();

        let plaintext = serialize_hint_plaintext(member_id, new_addr, relay_url);
        let sealed = self.encrypt_hint_envelope(
            (scope_id, active.key_id, active.membership_epoch),
            (secret, nonce),
            &plaintext,
            signature,
        )?;
        self.published_hints.push(sealed.clone());
        debug_assert!(!sealed.ciphertext.is_empty());
        debug_assert_eq!(sealed.signature.len(), 64);
        Ok(sealed)
    }

    fn encrypt_hint_envelope(
        &self,
        scope: (
            molten_core::fabric_transport::mesh_relay::RecipientScopeId,
            molten_core::fabric_transport::mesh_relay::ScopeKeyId,
            molten_core::fabric_transport::mesh_relay::MembershipEpoch,
        ),
        crypto: ([u8; 32], [u8; molten_core::fabric_transport::mesh_relay::HINT_NONCE_BYTES]),
        plaintext: &[u8],
        signature: Vec<u8>,
    ) -> Result<ScopedRebindHint, FederatedShellError> {
        let (scope_id, scope_key_id, membership_epoch) = scope;
        let (secret, nonce) = crypto;
        let mut envelope = molten_core::fabric_transport::mesh_relay::EncryptedHintEnvelope {
            profile_id: molten_core::fabric_transport::mesh_relay::MESH_RELAY_PROFILE_ID.to_owned(),
            cluster_id: self.registry.cluster_id.clone(),
            allowed_recipient_scope: scope_id,
            scope_key_id,
            membership_epoch,
            nonce,
            ciphertext_blake3: molten_core::fabric_transport::AckDigest::from_bytes([0u8; 32]),
            ciphertext_len_bytes: 0,
            aad_digest: molten_core::fabric_transport::AckDigest::from_bytes([0u8; 32]),
        };
        let aad_digest = molten_core::fabric_transport::mesh_relay::envelope_aad_digest(&envelope);
        let ciphertext = xor_keystream(&secret, &nonce, aad_digest.as_bytes(), plaintext);
        envelope.aad_digest = aad_digest;
        envelope.ciphertext_blake3 = molten_core::fabric_transport::AckDigest::from_payload(&ciphertext);
        envelope.ciphertext_len_bytes = u32::try_from(ciphertext.len())
            .map_err(|_| FederatedShellError::HintScopeDenied("hint ciphertext overflow".into()))?;
        debug_assert_eq!(ciphertext.len(), plaintext.len());
        debug_assert_eq!(usize::try_from(envelope.ciphertext_len_bytes), Ok(ciphertext.len()));
        Ok(ScopedRebindHint {
            envelope,
            ciphertext,
            signature,
        })
    }

    /// Attempts to decrypt a sealed rebind hint as `reader_member_id`, enforcing C1's
    /// `authorize_scope_decryption` so out-of-scope admitted members and revoked/old-key holders
    /// are denied fail-closed.
    pub fn open_rebind_hint(
        &self,
        reader_member_id: &str,
        current_epoch: u64,
        sealed: &ScopedRebindHint,
    ) -> Result<String, FederatedShellError> {
        let reader = molten_core::fabric_transport::mesh_relay::MemberId::new(reader_member_id)
            .map_err(|err| FederatedShellError::HintScopeDenied(format!("{err:?}")))?;
        let epoch = molten_core::fabric_transport::mesh_relay::MembershipEpoch::new(current_epoch)
            .map_err(|err| FederatedShellError::HintScopeDenied(format!("{err:?}")))?;
        let check = molten_core::fabric_transport::mesh_relay::ScopeDecryptionCheck {
            reader: &reader,
            cluster_id: &sealed.envelope.cluster_id,
            scope_id: &sealed.envelope.allowed_recipient_scope,
            key_id: &sealed.envelope.scope_key_id,
            current_epoch: epoch,
        };
        molten_core::fabric_transport::mesh_relay::authorize_scope_decryption(&self.registry, &check)
            .map_err(|err| FederatedShellError::HintScopeDenied(format!("{err:?}")))?;
        let secret = self
            .scope_secrets
            .get(&sealed.envelope.scope_key_id)
            .copied()
            .ok_or_else(|| FederatedShellError::HintScopeDenied("scope secret unavailable".into()))?;
        let plaintext =
            xor_keystream(&secret, &sealed.envelope.nonce, sealed.envelope.aad_digest.as_bytes(), &sealed.ciphertext);
        debug_assert_eq!(plaintext.len(), sealed.ciphertext.len());
        debug_assert!(!reader_member_id.is_empty());
        String::from_utf8(plaintext).map_err(|err| FederatedShellError::HintScopeDenied(format!("{err}")))
    }
}

fn serialize_hint_plaintext(member_id: &str, new_addr: std::net::SocketAddr, relay_url: Option<&str>) -> Vec<u8> {
    match relay_url {
        Some(url) => format!("member={member_id};addr={new_addr};relay={url}").into_bytes(),
        None => format!("member={member_id};addr={new_addr}").into_bytes(),
    }
}

fn xor_keystream(
    secret: &[u8; 32],
    nonce: &[u8; molten_core::fabric_transport::mesh_relay::HINT_NONCE_BYTES],
    aad: &[u8],
    data: &[u8],
) -> Vec<u8> {
    let mut hasher = blake3::Hasher::new_derive_key(HINT_STREAM_CIPHER_DOMAIN);
    hasher.update(secret);
    hasher.update(nonce);
    hasher.update(aad);
    let mut output = vec![0u8; data.len()];
    hasher.finalize_xof().fill(&mut output);
    for (byte, mask) in data.iter().zip(output.iter_mut()) {
        *mask ^= *byte;
    }
    output
}

/// Convenience helper constructing a [`ClusterId`] for test/shell wiring.
pub fn cluster_id(name: &str) -> Result<molten_core::fabric_transport::mesh_relay::ClusterId, FederatedShellError> {
    molten_core::fabric_transport::mesh_relay::ClusterId::new(name)
        .map_err(|err| FederatedShellError::HintScopeDenied(format!("{err:?}")))
}
