//! Per-recipient-scope key provisioning, rotation, and revocation rules.
//!
//! Enforces dedicated keys per `RecipientScopeId` (forbidding cluster-wide
//! shared keys and cross-scope key reuse) with explicit out-of-band bootstrap
//! and mandatory rotation retiring prior keys on membership epoch advance or
//! member revocation.

// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum KeyProvisioningSource {
    OutOfBandOperatorBootstrap { authority_ref: String },
    ClusterCaBootstrap { authority_ref: String },
    InBandHintBroadcast,
    ClusterWideSharedKey,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeKeyDescriptor {
    pub key_id: ScopeKeyId,
    pub cluster_id: ClusterId,
    pub scope_id: RecipientScopeId,
    pub membership_epoch: MembershipEpoch,
    pub key_generation: ScopeKeyGeneration,
    pub provisioning_source: KeyProvisioningSource,
    pub authorized_recipients: alloc::collections::BTreeSet<MemberId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeKeyRotationRequest {
    pub scope_id: RecipientScopeId,
    pub next_key_id: ScopeKeyId,
    pub next_membership_epoch: MembershipEpoch,
    pub next_key_generation: ScopeKeyGeneration,
    pub provisioning_source: KeyProvisioningSource,
    pub next_authorized_recipients: alloc::collections::BTreeSet<MemberId>,
    pub newly_revoked_members: alloc::collections::BTreeSet<MemberId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeDecryptionCheck<'a> {
    pub reader: &'a MemberId,
    pub cluster_id: &'a ClusterId,
    pub scope_id: &'a RecipientScopeId,
    pub key_id: &'a ScopeKeyId,
    pub current_epoch: MembershipEpoch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeKeyRegistry {
    pub cluster_id: ClusterId,
    pub active_keys: alloc::collections::BTreeMap<RecipientScopeId, ScopeKeyDescriptor>,
    pub retired_key_ids: alloc::collections::BTreeSet<ScopeKeyId>,
    pub revoked_members: alloc::collections::BTreeSet<MemberId>,
}

impl ScopeKeyRegistry {
    pub const fn new(cluster_id: ClusterId) -> Self {
        Self {
            cluster_id,
            active_keys: alloc::collections::BTreeMap::new(),
            retired_key_ids: alloc::collections::BTreeSet::new(),
            revoked_members: alloc::collections::BTreeSet::new(),
        }
    }

    pub fn is_member_revoked(&self, member_id: &MemberId) -> bool {
        self.revoked_members.contains(member_id)
    }

    pub fn is_key_retired(&self, key_id: &ScopeKeyId) -> bool {
        self.retired_key_ids.contains(key_id)
    }
}

/// Provisions a dedicated out-of-band key for a single `RecipientScopeId`.
pub fn provision_scope_key(
    registry: &ScopeKeyRegistry,
    descriptor: ScopeKeyDescriptor,
) -> Result<ScopeKeyRegistry, MeshRelayIssue> {
    if descriptor.cluster_id != registry.cluster_id {
        return Err(MeshRelayIssue::WrongCluster);
    }
    validate_provisioning_source(&descriptor.provisioning_source)?;
    validate_recipient_set(&descriptor.authorized_recipients, &registry.revoked_members)?;
    if registry.active_keys.contains_key(&descriptor.scope_id) {
        return Err(MeshRelayIssue::DuplicateScopeKey);
    }
    if registry.retired_key_ids.contains(&descriptor.key_id) {
        return Err(MeshRelayIssue::RetiredScopeKey);
    }
    if key_id_used_by_another_scope(&registry.active_keys, &descriptor.scope_id, &descriptor.key_id) {
        return Err(MeshRelayIssue::CrossScopeKeyReuseProhibited);
    }
    let mut next = registry.clone();
    next.active_keys.insert(descriptor.scope_id.clone(), descriptor);
    Ok(next)
}

/// Rotates a scope's key on membership epoch advance or member revocation,
/// retiring the previous key ID so old-key holders fail decryption.
pub fn rotate_scope_key(
    registry: &ScopeKeyRegistry,
    rotation: ScopeKeyRotationRequest,
) -> Result<ScopeKeyRegistry, MeshRelayIssue> {
    let current = registry.active_keys.get(&rotation.scope_id).ok_or(MeshRelayIssue::UnknownRecipientScope)?;
    validate_provisioning_source(&rotation.provisioning_source)?;
    if rotation.next_key_id == current.key_id || rotation.next_key_generation <= current.key_generation {
        return Err(MeshRelayIssue::ScopeKeyDidNotRotate);
    }
    if rotation.next_membership_epoch < current.membership_epoch {
        return Err(MeshRelayIssue::StaleMembershipEpoch {
            current: current.membership_epoch.get(),
            observed: rotation.next_membership_epoch.get(),
        });
    }
    if rotation.next_membership_epoch == current.membership_epoch && rotation.newly_revoked_members.is_empty() {
        return Err(MeshRelayIssue::KeyRotationRequired);
    }
    if registry.retired_key_ids.contains(&rotation.next_key_id) {
        return Err(MeshRelayIssue::RetiredScopeKey);
    }
    if key_id_used_by_another_scope(&registry.active_keys, &rotation.scope_id, &rotation.next_key_id) {
        return Err(MeshRelayIssue::CrossScopeKeyReuseProhibited);
    }
    let mut combined_revoked = registry.revoked_members.clone();
    combined_revoked.extend(rotation.newly_revoked_members.iter().cloned());
    validate_recipient_set(&rotation.next_authorized_recipients, &combined_revoked)?;

    let mut next = registry.clone();
    next.retired_key_ids.insert(current.key_id.clone());
    next.revoked_members = combined_revoked;
    next.active_keys.insert(rotation.scope_id.clone(), ScopeKeyDescriptor {
        key_id: rotation.next_key_id,
        cluster_id: registry.cluster_id.clone(),
        scope_id: rotation.scope_id,
        membership_epoch: rotation.next_membership_epoch,
        key_generation: rotation.next_key_generation,
        provisioning_source: rotation.provisioning_source,
        authorized_recipients: rotation.next_authorized_recipients,
    });
    debug_assert!(next.is_key_retired(&current.key_id));
    debug_assert!(next.active_keys.contains_key(&current.scope_id));
    Ok(next)
}

/// Authorizes whether `reader` may decrypt a fresh hint encrypted under
/// `(scope_id, key_id)` at `current_epoch`. Fails closed for out-of-scope
/// admitted members, revoked members, retired old keys, and stale epochs.
pub fn authorize_scope_decryption(
    registry: &ScopeKeyRegistry,
    check: &ScopeDecryptionCheck<'_>,
) -> Result<(), MeshRelayIssue> {
    if *check.cluster_id != registry.cluster_id {
        return Err(MeshRelayIssue::WrongCluster);
    }
    if registry.is_member_revoked(check.reader) {
        return Err(MeshRelayIssue::MemberRevoked);
    }
    if registry.is_key_retired(check.key_id) {
        return Err(MeshRelayIssue::RetiredScopeKey);
    }
    let active = registry.active_keys.get(check.scope_id).ok_or(MeshRelayIssue::UnknownRecipientScope)?;
    if active.key_id != *check.key_id {
        return Err(MeshRelayIssue::KeyScopeMismatch);
    }
    if active.membership_epoch != check.current_epoch {
        return Err(MeshRelayIssue::StaleMembershipEpoch {
            current: check.current_epoch.get(),
            observed: active.membership_epoch.get(),
        });
    }
    if !active.authorized_recipients.contains(check.reader) {
        return Err(MeshRelayIssue::RecipientNotInScope);
    }
    debug_assert_eq!(active.key_id, *check.key_id);
    debug_assert!(active.authorized_recipients.contains(check.reader));
    Ok(())
}

fn validate_provisioning_source(source: &KeyProvisioningSource) -> Result<(), MeshRelayIssue> {
    match source {
        KeyProvisioningSource::OutOfBandOperatorBootstrap { authority_ref }
        | KeyProvisioningSource::ClusterCaBootstrap { authority_ref } => {
            if crate::shared::is_canonical_blake3_ref(authority_ref) {
                Ok(())
            } else {
                Err(MeshRelayIssue::InvalidAuthorityRef)
            }
        }
        KeyProvisioningSource::InBandHintBroadcast => Err(MeshRelayIssue::InvalidKeyProvisioning),
        KeyProvisioningSource::ClusterWideSharedKey => Err(MeshRelayIssue::ClusterWideKeyProhibited),
    }
}

fn validate_recipient_set(
    recipients: &alloc::collections::BTreeSet<MemberId>,
    revoked_members: &alloc::collections::BTreeSet<MemberId>,
) -> Result<(), MeshRelayIssue> {
    if recipients.is_empty() {
        return Err(MeshRelayIssue::EmptyScopeRecipients);
    }
    let count = u32::try_from(recipients.len()).map_err(|_| MeshRelayIssue::CounterOverflow)?;
    if count > MAX_SCOPE_RECIPIENTS {
        return Err(MeshRelayIssue::BoundExceeded {
            field: "scope-authorized-recipients",
            actual: u64::from(count),
            maximum: u64::from(MAX_SCOPE_RECIPIENTS),
        });
    }
    if recipients.iter().any(|member| revoked_members.contains(member)) {
        return Err(MeshRelayIssue::MemberRevoked);
    }
    Ok(())
}

fn key_id_used_by_another_scope(
    active_keys: &alloc::collections::BTreeMap<RecipientScopeId, ScopeKeyDescriptor>,
    scope_id: &RecipientScopeId,
    key_id: &ScopeKeyId,
) -> bool {
    active_keys
        .iter()
        .any(|(other_scope, descriptor)| other_scope != scope_id && descriptor.key_id == *key_id)
}
