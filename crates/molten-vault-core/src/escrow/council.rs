//! `2-of-4` FROST root-authority quorum verification contracts and receipts.

/// Root authority action classes requiring `2-of-4` FROST threshold quorum authorization.
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum FrostRootActionKind {
    RootPolicyRotation,
    TrustAnchorAdmission,
    EmergencyRootKeyReissuance,
    ClusterKekRotation,
    EnforceRollbackToAudit,
}

impl FrostRootActionKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RootPolicyRotation => "root-policy-rotation",
            Self::TrustAnchorAdmission => "trust-anchor-admission",
            Self::EmergencyRootKeyReissuance => "emergency-root-key-reissuance",
            Self::ClusterKekRotation => "cluster-kek-rotation",
            Self::EnforceRollbackToAudit => "enforce-rollback-to-audit",
        }
    }
}

/// One hardware/physical custody domain's FROST partial signature submission.
///
/// Zeroizes raw partial signature bytes on drop and redacts them in `Debug`.
#[derive(Clone, Eq, PartialEq, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub struct FrostPartialSignatureSubmission {
    #[zeroize(skip)]
    pub domain_slot: super::CustodyDomainSlot,
    pub shard_index: u8,
    pub group_commitment_blake3: alloc::string::String,
    pub action_digest_blake3: alloc::string::String,
    pub partial_signature_bytes: alloc::vec::Vec<u8>,
    #[zeroize(skip)]
    pub hardware_attestation: Option<super::HardwareAttestationEvidence>,
}

impl core::fmt::Debug for FrostPartialSignatureSubmission {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FrostPartialSignatureSubmission")
            .field("domain_slot", &self.domain_slot)
            .field("shard_index", &self.shard_index)
            .field("group_commitment_blake3", &self.group_commitment_blake3)
            .field("action_digest_blake3", &self.action_digest_blake3)
            .field("partial_signature_bytes", &"[REDACTED]")
            .field("has_hardware_attestation", &self.hardware_attestation.is_some())
            .finish()
    }
}

/// Signing context verified by [`FrostSignatureVerifierPort::verify_and_aggregate`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrostSigningContext<'a> {
    pub group_commitment_blake3: &'a str,
    pub action_digest_blake3: &'a str,
}

/// Cryptographic verification port for externally produced FROST `2-of-4` partial and aggregated
/// signatures.
pub trait FrostSignatureVerifierPort {
    /// Verify that all supplied partial signatures belong to `ctx.group_commitment_blake3`, sign
    /// `ctx.action_digest_blake3`, and aggregate to a valid FROST group signature digest.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Unauthorized`] on any cryptographic failure.
    fn verify_and_aggregate(
        &self,
        ctx: FrostSigningContext<'_>,
        submissions: &[FrostPartialSignatureSubmission],
    ) -> core::result::Result<alloc::string::String, crate::identity::SecretError>;
}

/// Ports required by [`verify_frost_root_quorum`].
pub struct FrostQuorumVerifierPorts<'a> {
    pub frost_verifier: &'a dyn FrostSignatureVerifierPort,
    pub attestation_verifier: &'a dyn super::HardwareAttestationVerifierPort,
}

/// Request evaluated by [`verify_frost_root_quorum`].
pub struct FrostRootQuorumRequest<'a> {
    pub action_kind: FrostRootActionKind,
    pub action_digest_blake3: &'a str,
    pub submissions: &'a [FrostPartialSignatureSubmission],
    pub now_ms: u64,
}

/// Canonical non-secret receipt emitted when a `2-of-4` FROST root authority action succeeds.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrostRootQuorumReceipt {
    pub schema: alloc::string::String,
    pub action_kind: FrostRootActionKind,
    pub action_digest_blake3: alloc::string::String,
    pub group_commitment_blake3: alloc::string::String,
    pub participating_slots: alloc::vec::Vec<super::CustodyDomainSlot>,
    pub participating_indices: alloc::vec::Vec<u8>,
    pub aggregated_signature_digest_blake3: alloc::string::String,
    pub authorized_at_ms: u64,
    pub non_claims: alloc::vec::Vec<super::FrostCryptoNonClaim>,
    pub receipt_ref: alloc::string::String,
}

/// Verify a `2-of-4` FROST root-authority quorum fail-closed in `#![no_std]`.
///
/// Rejects `< 2` shares, duplicate shard indices, duplicate domain slots, unattested or
/// unverified interactive hardware slots, mismatched group/action digests, or failed FROST
/// cryptographic verification.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] on any policy, quorum, attestation, or signature
/// failure.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn verify_frost_root_quorum(
    policy: &super::RootCustodyDomainPolicy,
    ports: &FrostQuorumVerifierPorts<'_>,
    request: &FrostRootQuorumRequest<'_>,
) -> core::result::Result<FrostRootQuorumReceipt, crate::identity::SecretError> {
    policy.validate()?;
    let _ = crate::identity::encoding::decode_lower_hex_32(
        request.action_digest_blake3,
        crate::identity::FieldName("frost.action_digest_blake3"),
    )?;

    if request.submissions.len() < usize::from(policy.threshold_k) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "2-of-4 FROST root action requires at least {} distinct custody shares, got {}",
            policy.threshold_k,
            request.submissions.len()
        )));
    }

    let (participating_slots, participating_indices) = collect_frost_participants(policy, ports, request)?;

    let aggregated_signature_digest_blake3 = ports.frost_verifier.verify_and_aggregate(
        FrostSigningContext {
            group_commitment_blake3: &policy.group_commitment_blake3,
            action_digest_blake3: request.action_digest_blake3,
        },
        request.submissions,
    )?;
    let _ = crate::identity::encoding::decode_lower_hex_32(
        &aggregated_signature_digest_blake3,
        crate::identity::FieldName("frost.aggregated_signature_digest_blake3"),
    )?;

    let receipt_ref = compute_frost_quorum_receipt_ref(&FrostReceiptDigestInput {
        action_kind: request.action_kind,
        action_digest: request.action_digest_blake3,
        group_commitment: &policy.group_commitment_blake3,
        slots: &participating_slots,
        agg_sig_digest: &aggregated_signature_digest_blake3,
        now_ms: request.now_ms,
    });
    debug_assert!(participating_slots.len() >= usize::from(policy.threshold_k));
    debug_assert!(!receipt_ref.is_empty());
    Ok(FrostRootQuorumReceipt {
        schema: alloc::string::String::from(super::FROST_ROOT_QUORUM_RECEIPT_SCHEMA),
        action_kind: request.action_kind,
        action_digest_blake3: alloc::string::String::from(request.action_digest_blake3),
        group_commitment_blake3: policy.group_commitment_blake3.clone(),
        participating_slots,
        participating_indices,
        aggregated_signature_digest_blake3,
        authorized_at_ms: request.now_ms,
        non_claims: super::FROST_CRYPTO_NON_CLAIMS.to_vec(),
        receipt_ref,
    })
}

fn collect_frost_participants(
    policy: &super::RootCustodyDomainPolicy,
    ports: &FrostQuorumVerifierPorts<'_>,
    request: &FrostRootQuorumRequest<'_>,
) -> core::result::Result<(alloc::vec::Vec<super::CustodyDomainSlot>, alloc::vec::Vec<u8>), crate::identity::SecretError>
{
    let mut seen_slots = alloc::collections::BTreeSet::new();
    let mut seen_indices = alloc::collections::BTreeSet::new();
    let mut participating_slots = alloc::vec::Vec::with_capacity(request.submissions.len());
    let mut participating_indices = alloc::vec::Vec::with_capacity(request.submissions.len());
    for sub in request.submissions {
        validate_frost_submission(policy, ports.attestation_verifier, sub, request)?;
        if !seen_slots.insert(sub.domain_slot) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "duplicate custody domain `{}` in FROST quorum",
                sub.domain_slot.as_str()
            )));
        }
        if !seen_indices.insert(sub.shard_index) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "duplicate shard index {} in FROST quorum",
                sub.shard_index
            )));
        }
        participating_slots.push(sub.domain_slot);
        participating_indices.push(sub.shard_index);
    }
    debug_assert_eq!(participating_slots.len(), request.submissions.len());
    debug_assert_eq!(participating_indices.len(), participating_slots.len());
    Ok((participating_slots, participating_indices))
}

fn validate_frost_submission(
    policy: &super::RootCustodyDomainPolicy,
    attestation_verifier: &dyn super::HardwareAttestationVerifierPort,
    sub: &FrostPartialSignatureSubmission,
    request: &FrostRootQuorumRequest<'_>,
) -> core::result::Result<(), crate::identity::SecretError> {
    let Some(expected_index) = sub.domain_slot.primary_shard_index() else {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "secondary approver cannot substitute for a primary 2-of-4 FROST root custody shard",
        )));
    };
    if sub.shard_index != expected_index {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "FROST shard index {} does not match domain {} (expected {})",
            sub.shard_index,
            sub.domain_slot.as_str(),
            expected_index
        )));
    }
    if !crate::identity::encoding::ct_eq_str([&sub.group_commitment_blake3, &policy.group_commitment_blake3]) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "FROST share group commitment mismatch",
        )));
    }
    if !crate::identity::encoding::ct_eq_str([&sub.action_digest_blake3, request.action_digest_blake3]) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "FROST share action digest mismatch",
        )));
    }
    if sub.partial_signature_bytes.is_empty() {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "FROST partial signature payload must not be empty",
        )));
    }
    if sub.domain_slot.requires_hardware_attestation() {
        let Some(att) = &sub.hardware_attestation else {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "interactive custody domain `{}` requires fresh hardware attestation",
                sub.domain_slot.as_str()
            )));
        };
        let verified = super::verify_hardware_attestation(
            attestation_verifier,
            att,
            request.action_digest_blake3,
            request.now_ms,
        )?;
        if !super::enclave::domain_matches_attestation_root(sub.domain_slot, verified.root_kind()) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "hardware attestation root `{}` does not match custody domain `{}`",
                verified.root_kind().as_str(),
                sub.domain_slot.as_str()
            )));
        }
    }
    debug_assert_eq!(sub.shard_index, expected_index);
    debug_assert!(!sub.partial_signature_bytes.is_empty());
    Ok(())
}

struct FrostReceiptDigestInput<'a> {
    action_kind: FrostRootActionKind,
    action_digest: &'a str,
    group_commitment: &'a str,
    slots: &'a [super::CustodyDomainSlot],
    agg_sig_digest: &'a str,
    now_ms: u64,
}

fn compute_frost_quorum_receipt_ref(input: &FrostReceiptDigestInput<'_>) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(super::FROST_QUORUM_RECEIPT_DOMAIN);
    hasher.update(input.action_kind.as_str().as_bytes());
    hasher.update(input.action_digest.as_bytes());
    hasher.update(input.group_commitment.as_bytes());
    hasher.update(input.agg_sig_digest.as_bytes());
    hasher.update(&input.now_ms.to_le_bytes());
    for slot in input.slots {
        hasher.update(slot.as_str().as_bytes());
    }
    alloc::format!("blake3:{}", hasher.finalize().to_hex())
}
