//! Cryptographic audit-chain + capability-MAC verifier and error types for
//! [`super::BreakGlassLocalAdapter`].

use molten_capability_authority_core::zero_trust::BreakGlassDrillVerifierPort;

/// Typed fail-closed errors returned by [`super::BreakGlassLocalAdapter`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum BreakGlassError {
    Vault(String),
    AuthorityWitness(molten_capability_authority_core::zero_trust::ThresholdWitnessError),
    PersistenceFailed(String),
}

impl core::fmt::Display for BreakGlassError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Vault(msg) => write!(f, "vault break-glass recovery failed: {msg}"),
            Self::AuthorityWitness(err) => write!(f, "break-glass drill witness admission denied: {err}"),
            Self::PersistenceFailed(msg) => write!(f, "break-glass local audit persistence failed: {msg}"),
        }
    }
}

impl core::error::Error for BreakGlassError {}

/// Module-private [`BreakGlassDrillVerifierPort`] backed by
/// `molten_vault_core::verify_break_glass_audit_chain`
/// and `molten_vault_core::verify_capability_token`.
///
/// Kept non-public so external callers can NEVER pass a self-chosen signing key to forge a
/// [`super::VerifiedBreakGlassDrillWitness`]: production callers MUST go through
/// [`super::BreakGlassLocalAdapter::execute_drill_and_mint_witness`], which derives the MAC
/// key exclusively from a KEK reconstructed against
/// `SealedLocalRecoveryAnchor.kek_commitment_blake3` or unsealed from
/// `BreakGlassRecoveryPorts::recovery_signing_key_port`.
pub(super) struct VaultAuditChainBreakGlassVerifier<'a> {
    audit_chain: &'a [molten_vault_core::BreakGlassLocalAuditReceipt],
    capability: &'a molten_vault_core::BreakGlassRecoveryCapability,
    capability_signing_key: &'a molten_vault_core::CapabilityAuthorityKey,
}

impl<'a> VaultAuditChainBreakGlassVerifier<'a> {
    #[must_use]
    pub(super) const fn new(
        audit_chain: &'a [molten_vault_core::BreakGlassLocalAuditReceipt],
        capability: &'a molten_vault_core::BreakGlassRecoveryCapability,
        capability_signing_key: &'a molten_vault_core::CapabilityAuthorityKey,
    ) -> Self {
        Self {
            audit_chain,
            capability,
            capability_signing_key,
        }
    }

    fn verify_receipt_and_capability_invariants(
        &self,
        receipt: &molten_vault_core::BreakGlassLocalAuditReceipt,
        claim: &molten_capability_authority_core::zero_trust::BreakGlassDrillReceiptClaim,
    ) -> core::result::Result<(), molten_capability_authority_core::zero_trust::ThresholdWitnessError> {
        if receipt.node_id != claim.node_id || receipt.generation != claim.target_generation {
            return Err(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(
                String::from("verified break-glass receipt node_id or generation mismatch"),
            ));
        }
        if receipt.requires_network || receipt.requires_raft_quorum || !receipt.mandatory_kek_rotation_required {
            return Err(
                molten_capability_authority_core::zero_trust::ThresholdWitnessError::BreakGlassViolatesOfflineInvariant,
            );
        }
        if receipt.capability_ref != claim.capability_ref || self.capability.capability_ref != claim.capability_ref {
            return Err(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(
                String::from("break-glass capability_ref mismatch between audit receipt and capability"),
            ));
        }
        if self.capability.is_delegable {
            return Err(
                molten_capability_authority_core::zero_trust::ThresholdWitnessError::BreakGlassDelegationForbidden,
            );
        }
        if self.capability.node_id != claim.node_id {
            return Err(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(
                String::from("break-glass capability node_id mismatch"),
            ));
        }
        let ttl_ms = self.capability.expires_at_ms.saturating_sub(self.capability.issued_at_ms);
        if ttl_ms == 0 || ttl_ms > molten_vault_core::BREAK_GLASS_MAX_RECOVERY_TTL_SECS.saturating_mul(1_000) {
            return Err(
                molten_capability_authority_core::zero_trust::ThresholdWitnessError::BreakGlassTtlExceedsCeiling,
            );
        }
        debug_assert_eq!(receipt.node_id, claim.node_id);
        debug_assert!(!self.capability.is_delegable);
        Ok(())
    }
}

impl BreakGlassDrillVerifierPort for VaultAuditChainBreakGlassVerifier<'_> {
    fn is_break_glass_verifier_wired(&self) -> bool {
        true
    }

    fn verify_break_glass_drill(
        &self,
        claim: &molten_capability_authority_core::zero_trust::BreakGlassDrillReceiptClaim,
        now_secs: u64,
    ) -> core::result::Result<(), molten_capability_authority_core::zero_trust::ThresholdWitnessError> {
        if self.audit_chain.is_empty() {
            return Err(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(
                String::from("break-glass audit chain is empty"),
            ));
        }
        molten_vault_core::verify_break_glass_audit_chain(self.audit_chain).map_err(|err| {
            molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(format!(
                "audit chain verification failed: {err}"
            ))
        })?;

        let Some(receipt) =
            self.audit_chain.iter().find(|r| format!("blake3:{}", r.receipt_digest_blake3) == claim.receipt_ref)
        else {
            return Err(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(
                String::from("claimed break-glass receipt_ref not present in verified audit chain"),
            ));
        };

        self.verify_receipt_and_capability_invariants(receipt, claim)?;

        let verify_now_ms = now_secs.saturating_mul(1_000).max(self.capability.issued_at_ms);
        let expected_secret_id = molten_vault_core::SecretId::new(
            molten_vault_core::SecretScope::Machine(claim.node_id.clone()),
            String::from("break-glass-local-recovery"),
            String::from("capability"),
        )
        .map_err(|err| {
            molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(format!(
                "invalid break-glass secret id: {err}"
            ))
        })?;
        molten_vault_core::verify_capability_token(&molten_vault_core::VerifyCapabilityInput {
            key: self.capability_signing_key,
            token: &self.capability.token,
            expected_id: &expected_secret_id,
            expected_machine: &claim.node_id,
            expected_unit: "aspen-break-glass-recovery.service",
            now_ms: verify_now_ms,
        })
        .map_err(|err| {
            molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(format!(
                "capability token verification failed: {err}"
            ))
        })?;

        debug_assert!(!self.audit_chain.is_empty());
        debug_assert!(verify_now_ms >= self.capability.issued_at_ms);
        Ok(())
    }
}

pub(super) fn derive_verification_key(
    outcome: &molten_vault_core::BreakGlassRecoveryOutcome,
    anchor: &molten_vault_core::SealedLocalRecoveryAnchor,
    ports: &molten_vault_core::BreakGlassRecoveryPorts<'_>,
) -> Result<molten_vault_core::CapabilityAuthorityKey, BreakGlassError> {
    if let Some(kek) = &outcome.recovered_kek {
        return Ok(molten_vault_core::CapabilityAuthorityKey::from_bytes(
            molten_preserves_core::kamacite_v2::domain_blake3_bytes(super::RECOVERY_CAP_KEY_CONTEXT, kek.as_bytes()),
        ));
    }
    ports
        .recovery_signing_key_port
        .unseal_local_recovery_signing_key(&anchor.node_id, anchor.generation)
        .map_err(|err| BreakGlassError::Vault(err.to_string()))
}
