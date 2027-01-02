//! Per-scope encrypted signed address hint lookup backed by
//! `molten-core::fabric_transport::mesh_relay`.

// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;

/// Provenance tag attached to `iroh::address_lookup::Item` entries produced by verified hints.
pub const HINT_PROVENANCE: &str = "molten-encrypted-signed-hint-v1";

/// Configuration for initializing an [`EncryptedSignedHintLookup`] instance for one local member.
#[derive(Debug, Clone)]
pub struct HintResolverConfig {
    pub profile: MeshRelayProfileDescriptor,
    pub allowlist: OperatorRelayAllowlist,
    pub address_policy: AddressClassPolicy,
    pub cluster_id: ClusterId,
    pub recipient_scope: RecipientScopeId,
    pub reader_member_id: MemberId,
    pub initial_epoch: MembershipEpoch,
}

#[derive(Debug)]
pub(super) struct ResolverState {
    pub(super) profile: MeshRelayProfileDescriptor,
    pub(super) allowlist: OperatorRelayAllowlist,
    pub(super) address_policy: AddressClassPolicy,
    pub(super) cluster_id: ClusterId,
    pub(super) recipient_scope: RecipientScopeId,
    pub(super) reader_member_id: MemberId,
    pub(super) current_epoch: MembershipEpoch,
    pub(super) registry: ScopeKeyRegistry,
    pub(super) held_keys: std::collections::BTreeMap<ScopeKeyId, ScopeSecretKey>,
    pub(super) verified_peers: std::collections::BTreeMap<iroh::EndpointId, ValidatedHintLocators>,
    pub(super) revoked_members: std::collections::BTreeSet<MemberId>,
}

/// Native `iroh 1.5` address lookup backed by per-scope encrypted `SignedAddressHint` records.
#[derive(Debug, Clone)]
pub struct EncryptedSignedHintLookup {
    pub(super) state: std::sync::Arc<std::sync::RwLock<ResolverState>>,
    pub(super) resolved: std::sync::Arc<iroh::address_lookup::MemoryLookup>,
}

impl EncryptedSignedHintLookup {
    /// Creates a new lookup with zero pre-populated endpoints and zero plaintext fallback channels.
    pub fn new(config: HintResolverConfig) -> Result<Self, FrameError> {
        if config.profile.profile_id == DIRECT_LAN_STREAM_PROFILE {
            return Err(FrameError::Relay(MeshRelayIssue::DirectLanForbidsRelayOrDiscovery));
        }
        if config.profile.profile_id != MESH_RELAY_PROFILE_ID {
            return Err(FrameError::Relay(MeshRelayIssue::InvalidProfile));
        }
        let registry = ScopeKeyRegistry::new(config.cluster_id.clone());
        let state = ResolverState {
            profile: config.profile,
            allowlist: config.allowlist,
            address_policy: config.address_policy,
            cluster_id: config.cluster_id,
            recipient_scope: config.recipient_scope,
            reader_member_id: config.reader_member_id,
            current_epoch: config.initial_epoch,
            registry,
            held_keys: std::collections::BTreeMap::new(),
            verified_peers: std::collections::BTreeMap::new(),
            revoked_members: std::collections::BTreeSet::new(),
        };
        debug_assert_eq!(state.profile.profile_id, MESH_RELAY_PROFILE_ID);
        debug_assert!(state.verified_peers.is_empty());
        Ok(Self {
            state: std::sync::Arc::new(std::sync::RwLock::new(state)),
            resolved: std::sync::Arc::new(iroh::address_lookup::MemoryLookup::with_provenance(HINT_PROVENANCE)),
        })
    }

    /// Returns the underlying verified [`iroh::address_lookup::MemoryLookup`] (`impl
    /// AddressLookup`).
    pub fn as_address_lookup(&self) -> std::sync::Arc<iroh::address_lookup::MemoryLookup> {
        std::sync::Arc::clone(&self.resolved)
    }

    /// Provisions a per-scope key descriptor and (only if this reader is authorized in-scope)
    /// installs the corresponding symmetric [`ScopeSecretKey`].
    pub fn provision_scope_key(
        &self,
        descriptor: ScopeKeyDescriptor,
        secret_key: Option<ScopeSecretKey>,
    ) -> Result<(), FrameError> {
        let mut guard = self.state.write().map_err(|_| FrameError::LockPoisoned("hint-resolver"))?;
        let is_reader_authorized = descriptor.authorized_recipients.contains(&guard.reader_member_id);
        let key_id = descriptor.key_id.clone();
        guard.registry = provision_scope_key(&guard.registry, descriptor).map_err(FrameError::Relay)?;
        if is_reader_authorized && let Some(secret) = secret_key {
            if *secret.key_id() != key_id {
                return Err(FrameError::Relay(MeshRelayIssue::KeyScopeMismatch));
            }
            guard.held_keys.insert(key_id, secret);
        }
        Ok(())
    }

    /// Rotates a scope's key on membership epoch advance or member revocation, dropping the
    /// retired secret key and purging stale/revoked endpoints from the live `AddressLookup`.
    pub fn rotate_scope_key(
        &self,
        rotation: ScopeKeyRotationRequest,
        next_secret_key: Option<ScopeSecretKey>,
    ) -> Result<(), FrameError> {
        let mut guard = self.state.write().map_err(|_| FrameError::LockPoisoned("hint-resolver"))?;
        let next_epoch = rotation.next_membership_epoch;
        let next_key_id = rotation.next_key_id.clone();
        let is_reader_authorized = rotation.next_authorized_recipients.contains(&guard.reader_member_id);
        let newly_revoked = rotation.newly_revoked_members.clone();
        guard.registry = rotate_scope_key(&guard.registry, rotation).map_err(FrameError::Relay)?;
        guard.current_epoch = next_epoch;
        guard.revoked_members.extend(newly_revoked);
        let retired = guard.registry.retired_key_ids.clone();
        guard.held_keys.retain(|key_id, _| !retired.contains(key_id));
        if is_reader_authorized && let Some(secret) = next_secret_key {
            if *secret.key_id() != next_key_id {
                return Err(FrameError::Relay(MeshRelayIssue::KeyScopeMismatch));
            }
            guard.held_keys.insert(next_key_id, secret);
        }
        purge_stale_or_revoked(&mut guard, &self.resolved);
        debug_assert_eq!(guard.current_epoch, next_epoch);
        debug_assert!(retired.iter().all(|id| !guard.held_keys.contains_key(id)));
        Ok(())
    }

    /// Validates, decrypts with the reader's provisioned per-scope key, verifies the Ed25519
    /// signature, and publishes verified non-authoritative locators into `AddressLookup`.
    pub fn ingest_sealed_hint(
        &self,
        sealed: &SealedAddressHint,
        observed_now_ms: TimestampMs,
        minimum_member_generation: MeshGeneration,
    ) -> Result<ValidatedHintLocators, FrameError> {
        let mut guard = self.state.write().map_err(|_| FrameError::LockPoisoned("hint-resolver"))?;
        let context = build_validation_context(&guard, observed_now_ms, minimum_member_generation);
        validate_encrypted_hint_envelope(&sealed.envelope, &guard.registry, &context).map_err(FrameError::Relay)?;
        let Some(secret_key) = guard.held_keys.get(&sealed.envelope.scope_key_id) else {
            return Err(FrameError::DecryptionFailed);
        };
        let (hint, sig_status) = open_signed_hint(secret_key, sealed)?;
        let submission = SignedHintSubmission {
            hint: &hint,
            signature: &sig_status,
            envelope: &sealed.envelope,
        };
        let validated =
            validate_signed_address_hint(&submission, &guard.registry, &context).map_err(FrameError::Relay)?;
        let endpoint_id = codec::parse_endpoint_id(&validated.signer_endpoint_id)?;
        let endpoint_info = codec::build_endpoint_info(endpoint_id, &validated.locators)?;
        self.resolved.set_endpoint_info(endpoint_info);
        guard.verified_peers.insert(endpoint_id, validated.clone());
        debug_assert!(guard.verified_peers.contains_key(&endpoint_id));
        debug_assert!(!validated.locators.is_empty());
        Ok(validated)
    }

    /// Attempts direct cryptographic decryption of `sealed` using an arbitrary caller-held key.
    pub fn try_decrypt_with_held_key(
        &self,
        sealed: &SealedAddressHint,
        held_key: &ScopeSecretKey,
    ) -> Result<SignedAddressHint, FrameError> {
        let (hint, _sig_status) = open_signed_hint(held_key, sealed)?;
        Ok(hint)
    }
}

impl iroh::address_lookup::AddressLookupBuilder for EncryptedSignedHintLookup {
    fn into_address_lookup(
        self,
        _endpoint: &iroh::Endpoint,
    ) -> Result<impl iroh::address_lookup::AddressLookup, iroh::address_lookup::AddressLookupBuilderError> {
        Ok(self.resolved)
    }
}

fn build_validation_context(
    guard: &ResolverState,
    observed_now_ms: TimestampMs,
    minimum_member_generation: MeshGeneration,
) -> HintValidationContext {
    HintValidationContext {
        profile: guard.profile.clone(),
        allowlist: guard.allowlist.clone(),
        address_policy: guard.address_policy,
        expected_cluster_id: guard.cluster_id.clone(),
        expected_recipient_scope: guard.recipient_scope.clone(),
        reader_member_id: guard.reader_member_id.clone(),
        current_membership_epoch: guard.current_epoch,
        minimum_member_generation,
        observed_now_ms,
        revoked_members: guard.revoked_members.clone(),
    }
}

fn purge_stale_or_revoked(guard: &mut ResolverState, resolver: &iroh::address_lookup::MemoryLookup) {
    let stale_ids = guard
        .verified_peers
        .iter()
        .filter(|(_, locators)| {
            locators.membership_epoch < guard.current_epoch
                || guard.revoked_members.contains(&locators.member_id)
                || guard.registry.is_member_revoked(&locators.member_id)
        })
        .map(|(endpoint_id, _)| *endpoint_id)
        .collect::<Vec<_>>();
    for endpoint_id in stale_ids {
        guard.verified_peers.remove(&endpoint_id);
        let _removed = resolver.remove_endpoint_info(endpoint_id);
    }
}
