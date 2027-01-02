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
    let hasher = blake3::Hasher::new_derive_key(HINT_SIGNING_DOMAIN);
    let hasher = hash_hint_header(hasher, hint);
    let hasher = hash_hint_addrs(hasher, &hint.bounded_addrs);
    crate::fabric_transport::AckDigest::from_bytes(*hasher.finalize().as_bytes())
}

fn hash_hint_header(mut hasher: blake3::Hasher, hint: &SignedAddressHint) -> blake3::Hasher {
    for (label, value) in [
        ("schema", MESH_RELAY_HINT_SCHEMA),
        ("profile_id", hint.profile_id.as_str()),
        ("cluster_id", hint.cluster_id.as_str()),
        ("member_id", hint.member_id.as_str()),
    ] {
        crate::shared::hash_framed_text(&mut hasher, crate::shared::Label(label), value);
    }
    crate::shared::hash_framed_bytes(&mut hasher, "membership_epoch", &hint.membership_epoch.get().to_le_bytes());
    crate::shared::hash_framed_bytes(&mut hasher, "generation", &hint.generation.get().to_le_bytes());
    let scope = hint.allowed_recipient_scope.as_str();
    crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("allowed_recipient_scope"), scope);
    crate::shared::hash_framed_bytes(&mut hasher, "issued_at_ms", &hint.issued_at_ms.get().to_le_bytes());
    crate::shared::hash_framed_bytes(&mut hasher, "expires_at_ms", &hint.expires_at_ms.get().to_le_bytes());
    let signer = hint.signer_endpoint_id.as_str();
    crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("signer_endpoint_id"), signer);
    hasher
}

fn hash_hint_addrs(mut hasher: blake3::Hasher, addrs: &[HintAddress]) -> blake3::Hasher {
    for addr in addrs {
        match addr {
            HintAddress::DirectSocket(socket) => {
                crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("addr.direct"), &format!("{socket}"));
            }
            HintAddress::AllowlistedRelay(url) => {
                crate::shared::hash_framed_text(&mut hasher, crate::shared::Label("addr.relay"), url.as_str());
            }
        }
    }
    hasher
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
    debug_assert_eq!(envelope.profile_id, MESH_RELAY_PROFILE_ID);
    debug_assert_eq!(envelope.aad_digest, envelope_aad_digest(envelope));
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
    debug_assert!(hint.generation >= context.minimum_member_generation);
    debug_assert!(!hint.bounded_addrs.is_empty());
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
    let (issued, expires) = (hint.issued_at_ms.get(), hint.expires_at_ms.get());
    let ttl_ms = expires
        .checked_sub(issued)
        .filter(|&t| t > 0 && t <= context.profile.max_hint_ttl_ms.get())
        .ok_or(MeshRelayIssue::InvalidValidityWindow)?;
    let (now_ms, skew_ms) = (context.observed_now_ms.get(), context.profile.max_clock_skew_ms.get());
    if issued > now_ms.checked_add(skew_ms).ok_or(MeshRelayIssue::TimestampOverflow)? {
        return Err(MeshRelayIssue::IssuedBeyondClockSkew);
    }
    if now_ms >= expires.checked_add(skew_ms).ok_or(MeshRelayIssue::TimestampOverflow)? {
        return Err(MeshRelayIssue::HintExpiredBeyondClockSkew);
    }
    debug_assert!(expires > issued);
    debug_assert!(ttl_ms <= context.profile.max_hint_ttl_ms.get());
    Ok(())
}
