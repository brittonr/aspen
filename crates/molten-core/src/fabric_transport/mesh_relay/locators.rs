//! Encrypted, per-recipient-scope `SignedAddressHint` validation rules.
//!
//! Enforces complete domain binding (`profile_id`, `cluster_id`, `member_id`,
//! `membership_epoch`, `generation`, `allowed_recipient_scope`, `bounded_addrs`,
//! `issued_at_ms`, `expires_at_ms`), address-class admission, clock-skew bounds,
//! revocation, and strict non-authoritative locator semantics.

// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const HINT_SIGNING_DOMAIN: &str = "molten.fabric_transport.signed_address_hint.v1";
const HINT_ENVELOPE_AAD_DOMAIN: &str = "molten.fabric_transport.encrypted_hint_aad.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedAddressHint {
    pub profile_id: String,
    pub cluster_id: ClusterId,
    pub member_id: MemberId,
    pub membership_epoch: MembershipEpoch,
    pub generation: crate::fabric_transport::MeshGeneration,
    pub allowed_recipient_scope: RecipientScopeId,
    pub bounded_addrs: Vec<HintAddress>,
    pub issued_at_ms: TimestampMs,
    pub expires_at_ms: TimestampMs,
    pub signer_endpoint_id: crate::fabric_transport::MeshEndpointId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum HintSignatureStatus {
    Verified {
        signer_endpoint_id: crate::fabric_transport::MeshEndpointId,
        signed_digest: crate::fabric_transport::AckDigest,
    },
    MissingOrInvalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedHintEnvelope {
    pub profile_id: String,
    pub cluster_id: ClusterId,
    pub allowed_recipient_scope: RecipientScopeId,
    pub scope_key_id: ScopeKeyId,
    pub membership_epoch: MembershipEpoch,
    pub nonce: [u8; HINT_NONCE_BYTES],
    pub ciphertext_blake3: crate::fabric_transport::AckDigest,
    pub ciphertext_len_bytes: u32,
    pub aad_digest: crate::fabric_transport::AckDigest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HintValidationContext {
    pub profile: MeshRelayProfileDescriptor,
    pub allowlist: OperatorRelayAllowlist,
    pub address_policy: AddressClassPolicy,
    pub expected_cluster_id: ClusterId,
    pub expected_recipient_scope: RecipientScopeId,
    pub reader_member_id: MemberId,
    pub current_membership_epoch: MembershipEpoch,
    pub minimum_member_generation: crate::fabric_transport::MeshGeneration,
    pub observed_now_ms: TimestampMs,
    pub revoked_members: alloc::collections::BTreeSet<MemberId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LocatorAuthorityClaim {
    NonAuthoritativeLocatorOnly,
}

impl LocatorAuthorityClaim {
    pub const fn is_authority_grant(self) -> bool {
        match self {
            Self::NonAuthoritativeLocatorOnly => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedHintLocators {
    pub member_id: MemberId,
    pub signer_endpoint_id: crate::fabric_transport::MeshEndpointId,
    pub generation: crate::fabric_transport::MeshGeneration,
    pub membership_epoch: MembershipEpoch,
    pub locators: Vec<HintAddress>,
    pub authority_claim: LocatorAuthorityClaim,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedHintSubmission<'a> {
    pub hint: &'a SignedAddressHint,
    pub signature: &'a HintSignatureStatus,
    pub envelope: &'a EncryptedHintEnvelope,
}

/// Computes the canonical domain-separated BLAKE3 signing digest over every
/// bound field of a `SignedAddressHint`.
pub fn hint_signing_digest(hint: &SignedAddressHint) -> crate::fabric_transport::AckDigest {
    let mut hasher = blake3::Hasher::new_derive_key(HINT_SIGNING_DOMAIN);
    crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("schema"), MESH_RELAY_HINT_SCHEMA);
    crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("profile_id"), &hint.profile_id);
    crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("cluster_id"), hint.cluster_id.as_str());
    crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("member_id"), hint.member_id.as_str());
    crate::shared::hash_framed_bytes(&mut hasher, "membership_epoch", &hint.membership_epoch.get().to_le_bytes());
    crate::shared::hash_framed_bytes(&mut hasher, "generation", &hint.generation.get().to_le_bytes());
    crate::shared::hash_framed_text(
        &mut hasher,
        crate::shared::Label("allowed_recipient_scope"),
        hint.allowed_recipient_scope.as_str(),
    );
    crate::shared::hash_framed_bytes(&mut hasher, "issued_at_ms", &hint.issued_at_ms.get().to_le_bytes());
    crate::shared::hash_framed_bytes(&mut hasher, "expires_at_ms", &hint.expires_at_ms.get().to_le_bytes());
    crate::shared::hash_framed_text(
        &mut hasher,
        crate::shared::Label("signer_endpoint_id"),
        hint.signer_endpoint_id.as_str(),
    );
    for addr in &hint.bounded_addrs {
        match addr {
            HintAddress::DirectSocket(socket) => {
                crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("addr.direct"), &format!("{socket}"));
            }
            HintAddress::AllowlistedRelay(url) => {
                crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("addr.relay"), url.as_str());
            }
        }
    }
    crate::fabric_transport::AckDigest::from_bytes(*hasher.finalize().as_bytes())
}

/// Computes the canonical AAD digest binding an `EncryptedHintEnvelope` to its
/// profile, cluster, recipient scope, scope key, and membership epoch.
pub fn envelope_aad_digest(envelope: &EncryptedHintEnvelope) -> crate::fabric_transport::AckDigest {
    let mut hasher = blake3::Hasher::new_derive_key(HINT_ENVELOPE_AAD_DOMAIN);
    crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("profile_id"), &envelope.profile_id);
    crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("cluster_id"), envelope.cluster_id.as_str());
    crate::shared::hash_framed_text(
        &mut hasher,
        crate::shared::Label("allowed_recipient_scope"),
        envelope.allowed_recipient_scope.as_str(),
    );
    crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("scope_key_id"), envelope.scope_key_id.as_str());
    crate::shared::hash_framed_bytes(&mut hasher, "membership_epoch", &envelope.membership_epoch.get().to_le_bytes());
    crate::fabric_transport::AckDigest::from_bytes(*hasher.finalize().as_bytes())
}

/// Validates an encrypted hint envelope before decryption, ensuring the reader
/// holds an active, unrevoked, in-scope key for the current membership epoch.
pub fn validate_encrypted_hint_envelope(
    envelope: &EncryptedHintEnvelope,
    key_registry: &ScopeKeyRegistry,
    context: &HintValidationContext,
) -> Result<(), MeshRelayIssue> {
    if envelope.profile_id == crate::fabric_transport::DIRECT_LAN_STREAM_PROFILE
        || context.profile.profile_id == crate::fabric_transport::DIRECT_LAN_STREAM_PROFILE
    {
        return Err(MeshRelayIssue::DirectLanForbidsRelayOrDiscovery);
    }
    if envelope.profile_id != MESH_RELAY_PROFILE_ID || context.profile.profile_id != MESH_RELAY_PROFILE_ID {
        return Err(MeshRelayIssue::ProfileMismatch);
    }
    if envelope.cluster_id != context.expected_cluster_id {
        return Err(MeshRelayIssue::WrongCluster);
    }
    if envelope.allowed_recipient_scope != context.expected_recipient_scope {
        return Err(MeshRelayIssue::WrongRecipientScope);
    }
    if envelope.membership_epoch != context.current_membership_epoch {
        return Err(MeshRelayIssue::StaleMembershipEpoch {
            current: context.current_membership_epoch.get(),
            observed: envelope.membership_epoch.get(),
        });
    }
    if envelope.nonce.iter().all(|byte| *byte == 0) {
        return Err(MeshRelayIssue::InvalidEnvelopeNonce);
    }
    if envelope.ciphertext_len_bytes == 0 || envelope.ciphertext_len_bytes > MAX_ENCRYPTED_HINT_CIPHERTEXT_BYTES {
        return Err(MeshRelayIssue::InvalidCiphertextBounds);
    }
    if envelope.aad_digest != envelope_aad_digest(envelope) {
        return Err(MeshRelayIssue::InvalidEnvelopeAad);
    }
    if context.revoked_members.contains(&context.reader_member_id) {
        return Err(MeshRelayIssue::MemberRevoked);
    }
    authorize_scope_decryption(key_registry, &ScopeDecryptionCheck {
        reader: &context.reader_member_id,
        cluster_id: &envelope.cluster_id,
        scope_id: &envelope.allowed_recipient_scope,
        key_id: &envelope.scope_key_id,
        current_epoch: context.current_membership_epoch,
    })
}

/// Validates a decrypted `SignedAddressHint` against its outer envelope,
/// Ed25519 signature verification status, revocation set, generation fence,
/// bounded clock-skew window, and address-class/relay allowlist rules.
pub fn validate_signed_address_hint(
    submission: &SignedHintSubmission<'_>,
    key_registry: &ScopeKeyRegistry,
    context: &HintValidationContext,
) -> Result<ValidatedHintLocators, MeshRelayIssue> {
    let hint = submission.hint;
    validate_encrypted_hint_envelope(submission.envelope, key_registry, context)?;
    validate_inner_outer_binding(hint, submission.envelope)?;
    if context.revoked_members.contains(&hint.member_id) || key_registry.is_member_revoked(&hint.member_id) {
        return Err(MeshRelayIssue::MemberRevoked);
    }
    if hint.generation < context.minimum_member_generation {
        return Err(MeshRelayIssue::StaleHintGeneration {
            minimum: context.minimum_member_generation.get(),
            observed: hint.generation.get(),
        });
    }
    verify_signature_status(hint, submission.signature)?;
    validate_hint_time_window(hint, context)?;
    validate_hint_address_set(
        &hint.bounded_addrs,
        context.profile.max_addrs_per_hint,
        context.address_policy,
        &context.allowlist,
    )?;
    Ok(ValidatedHintLocators {
        member_id: hint.member_id.clone(),
        signer_endpoint_id: hint.signer_endpoint_id.clone(),
        generation: hint.generation,
        membership_epoch: hint.membership_epoch,
        locators: hint.bounded_addrs.clone(),
        authority_claim: LocatorAuthorityClaim::NonAuthoritativeLocatorOnly,
    })
}

fn validate_inner_outer_binding(
    hint: &SignedAddressHint,
    envelope: &EncryptedHintEnvelope,
) -> Result<(), MeshRelayIssue> {
    if hint.profile_id != envelope.profile_id || hint.cluster_id != envelope.cluster_id {
        return Err(MeshRelayIssue::InnerOuterBindingMismatch);
    }
    if hint.allowed_recipient_scope != envelope.allowed_recipient_scope
        || hint.membership_epoch != envelope.membership_epoch
    {
        return Err(MeshRelayIssue::InnerOuterBindingMismatch);
    }
    Ok(())
}

fn verify_signature_status(hint: &SignedAddressHint, signature: &HintSignatureStatus) -> Result<(), MeshRelayIssue> {
    match signature {
        HintSignatureStatus::MissingOrInvalid => Err(MeshRelayIssue::InvalidSignature),
        HintSignatureStatus::Verified {
            signer_endpoint_id,
            signed_digest,
        } => {
            if *signer_endpoint_id == hint.signer_endpoint_id && *signed_digest == hint_signing_digest(hint) {
                Ok(())
            } else {
                Err(MeshRelayIssue::InvalidSignature)
            }
        }
    }
}

fn validate_hint_time_window(hint: &SignedAddressHint, context: &HintValidationContext) -> Result<(), MeshRelayIssue> {
    let issued = hint.issued_at_ms.get();
    let expires = hint.expires_at_ms.get();
    if expires <= issued {
        return Err(MeshRelayIssue::InvalidValidityWindow);
    }
    let ttl_ms = expires.checked_sub(issued).ok_or(MeshRelayIssue::TimestampOverflow)?;
    if ttl_ms > context.profile.max_hint_ttl_ms.get() {
        return Err(MeshRelayIssue::InvalidValidityWindow);
    }
    let skew_ms = context.profile.max_clock_skew_ms.get();
    let now_plus_skew = context.observed_now_ms.get().checked_add(skew_ms).ok_or(MeshRelayIssue::TimestampOverflow)?;
    if issued > now_plus_skew {
        return Err(MeshRelayIssue::IssuedBeyondClockSkew);
    }
    let effective_expiry = expires.checked_add(skew_ms).ok_or(MeshRelayIssue::TimestampOverflow)?;
    if context.observed_now_ms.get() >= effective_expiry {
        return Err(MeshRelayIssue::HintExpiredBeyondClockSkew);
    }
    Ok(())
}
