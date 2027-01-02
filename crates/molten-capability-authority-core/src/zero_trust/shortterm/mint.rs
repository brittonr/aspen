//! Witness admission functions for `2-of-4` threshold quorum and offline Break-Glass Local
//! Recovery drills (`t6`).

use super::*;

/// Verifies a `2-of-4` threshold root approval claim and mints [`VerifiedThresholdQuorumWitness`].
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn admit_threshold_root_quorum_witness(
    claim: &ThresholdRootApprovalClaim,
    verifier: &dyn ThresholdApprovalVerifierPort,
    now_secs: u64,
) -> core::result::Result<VerifiedThresholdQuorumWitness, ThresholdWitnessError> {
    if !verifier.is_threshold_verifier_wired() {
        return Err(ThresholdWitnessError::UnwiredThresholdVerifier);
    }
    if !crate::zero_trust::attestation::is_valid_cohort_ref(&claim.cohort_id) {
        return Err(ThresholdWitnessError::InvalidCohortOrNodeId);
    }
    if claim.target_generation == 0 {
        return Err(ThresholdWitnessError::InvalidGeneration);
    }
    if claim.primary_pocket_anchor != RootCustodyDomain::IphoneSecureEnclaveFaceId {
        return Err(ThresholdWitnessError::PrimaryPocketAnchorDisplaced);
    }
    if molten_preserves_core::identity::validate_ref(&claim.quorum_receipt_ref).is_err() {
        return Err(ThresholdWitnessError::InvalidContentRef("quorum_receipt_ref"));
    }
    if claim.recorded_at_secs > now_secs {
        return Err(ThresholdWitnessError::ReceiptInFutureOrExpired);
    }
    let mut seen = alloc::collections::BTreeSet::new();
    let mut primary_count = 0usize;
    for domain in &claim.participating_domains {
        if !seen.insert(*domain) {
            return Err(ThresholdWitnessError::DuplicateCustodyDomain);
        }
        if domain.is_primary_slot() {
            primary_count = primary_count.saturating_add(1);
        }
    }
    if seen.len() < 2 || primary_count == 0 {
        return Err(ThresholdWitnessError::InsufficientThresholdQuorum);
    }

    verifier.verify_threshold_quorum(claim, now_secs)?;

    let domain_vals = seen.iter().map(|d| molten_preserves_core::build::string(d.as_str())).collect();
    let witness_val = molten_preserves_core::build::record("verified-threshold-quorum-witness-v1", alloc::vec![
        molten_preserves_core::build::string(THRESHOLD_QUORUM_WITNESS_SCHEMA),
        molten_preserves_core::build::string(claim.action.as_str()),
        molten_preserves_core::build::string(&claim.cohort_id),
        molten_preserves_core::build::u64_value(claim.target_generation),
        molten_preserves_core::build::sequence(domain_vals),
        molten_preserves_core::build::string(&claim.quorum_receipt_ref),
        molten_preserves_core::build::u64_value(claim.recorded_at_secs),
    ]);
    let witness_ref = molten_preserves_core::build::canonical_hash(&witness_val);
    debug_assert!(seen.len() >= 2);
    debug_assert!(!witness_ref.is_empty());
    Ok(VerifiedThresholdQuorumWitness {
        action: claim.action,
        cohort_id: claim.cohort_id.clone(),
        target_generation: claim.target_generation,
        participating_domains: seen.into_iter().collect(),
        quorum_receipt_ref: claim.quorum_receipt_ref.clone(),
        recorded_at_secs: claim.recorded_at_secs,
        witness_ref,
    })
}

/// Verifies an offline zero-network, zero-Raft Break-Glass Local Recovery drill receipt and mints
/// [`VerifiedBreakGlassDrillWitness`].
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn verify_break_glass_drill_receipt(
    claim: &BreakGlassDrillReceiptClaim,
    verifier: &dyn BreakGlassDrillVerifierPort,
    now_secs: u64,
) -> core::result::Result<VerifiedBreakGlassDrillWitness, ThresholdWitnessError> {
    if !verifier.is_break_glass_verifier_wired() {
        return Err(ThresholdWitnessError::UnwiredBreakGlassDrillVerifier);
    }
    if !crate::zero_trust::attestation::is_valid_cohort_ref(&claim.node_id)
        || !crate::zero_trust::attestation::is_valid_cohort_ref(&claim.cohort_id)
    {
        return Err(ThresholdWitnessError::InvalidCohortOrNodeId);
    }
    if claim.target_generation == 0 {
        return Err(ThresholdWitnessError::InvalidGeneration);
    }
    if molten_preserves_core::identity::validate_ref(&claim.receipt_ref).is_err() {
        return Err(ThresholdWitnessError::InvalidContentRef("receipt_ref"));
    }
    if molten_preserves_core::identity::validate_ref(&claim.capability_ref).is_err() {
        return Err(ThresholdWitnessError::InvalidContentRef("capability_ref"));
    }
    if claim.requires_network || claim.requires_raft_quorum {
        return Err(ThresholdWitnessError::BreakGlassViolatesOfflineInvariant);
    }
    if claim.is_delegable {
        return Err(ThresholdWitnessError::BreakGlassDelegationForbidden);
    }
    if claim.ttl_secs == 0 || claim.ttl_secs > crate::zero_trust::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS {
        return Err(ThresholdWitnessError::BreakGlassTtlExceedsCeiling);
    }
    if !claim.mandatory_kek_rotation_required {
        return Err(ThresholdWitnessError::BreakGlassRotationRequired);
    }
    if claim.recorded_at_secs > now_secs
        || now_secs.saturating_sub(claim.recorded_at_secs) > MAX_BREAK_GLASS_DRILL_AGE_SECS
    {
        return Err(ThresholdWitnessError::ReceiptInFutureOrExpired);
    }

    verifier.verify_break_glass_drill(claim, now_secs)?;

    let witness_val = molten_preserves_core::build::record("verified-break-glass-drill-witness-v1", alloc::vec![
        molten_preserves_core::build::string(BREAK_GLASS_DRILL_WITNESS_SCHEMA),
        molten_preserves_core::build::string(&claim.node_id),
        molten_preserves_core::build::string(&claim.cohort_id),
        molten_preserves_core::build::u64_value(claim.target_generation),
        molten_preserves_core::build::string(&claim.receipt_ref),
        molten_preserves_core::build::string(&claim.capability_ref),
        molten_preserves_core::build::string(&claim.recovery_method),
        molten_preserves_core::build::u64_value(claim.recorded_at_secs),
    ]);
    let witness_ref = molten_preserves_core::build::canonical_hash(&witness_val);
    debug_assert!(claim.mandatory_kek_rotation_required);
    debug_assert!(!witness_ref.is_empty());
    Ok(VerifiedBreakGlassDrillWitness {
        node_id: claim.node_id.clone(),
        cohort_id: claim.cohort_id.clone(),
        target_generation: claim.target_generation,
        receipt_ref: claim.receipt_ref.clone(),
        capability_ref: claim.capability_ref.clone(),
        recorded_at_secs: claim.recorded_at_secs,
        witness_ref,
    })
}
