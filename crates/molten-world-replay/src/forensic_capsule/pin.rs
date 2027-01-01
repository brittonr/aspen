/// Direct `molten-retention-core` pinner registering a [`SealedForensicCapsule`] into
/// [`ContinuityRetentionLedger`] using a canonical `VerifiedRetentionAuthorityWitness` (zero
/// inverted dependency on `molten-node-host`).
///
/// # Errors
/// Returns [`ForensicCapsuleError::RetentionHoldPinFailed`] if digest parsing or ledger hold
/// admission fails.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]
pub fn pin_forensic_capsule_in_ledger(
    ledger: &mut molten_retention_core::continuity_holds::ContinuityRetentionLedger,
    capsule: &super::types::SealedForensicCapsule,
    input: super::types::ForensicCapsulePinInput,
) -> Result<super::types::ForensicCapsuleRetentionPin, super::types::ForensicCapsuleError> {
    let super::types::ForensicCapsulePinInput {
        authority_witness,
        policy_refs,
        now_tick,
        hold_ttl_ticks,
    } = input;
    let hold_name = super::types::forensic_capsule_hold_name(&capsule.capsule_ref);
    let byte_len = u64::try_from(capsule.canonical_bytes.len()).map_err(|err| {
        super::types::ForensicCapsuleError::RetentionHoldPinFailed(format!("capsule byte length overflow: {err}"))
    })?;
    let capsule_blob =
        molten_retention_core::continuity_holds::MantleCasBlobRef::parse(&capsule.capsule_ref, None, byte_len)
            .map_err(|err| super::types::ForensicCapsuleError::RetentionHoldPinFailed(err.to_string()))?;
    let boundary_blob =
        molten_retention_core::continuity_holds::MantleCasBlobRef::parse(&capsule.replay_boundary_ref, None, 0)
            .map_err(|err| super::types::ForensicCapsuleError::RetentionHoldPinFailed(err.to_string()))?;
    let parsed_policies = policy_refs
        .iter()
        .map(|raw| {
            molten_retention_core::continuity_holds::MantleCasBlobRef::parse(raw, None, 0)
                .map(|parsed| parsed.blob_ref)
                .map_err(|err| super::types::ForensicCapsuleError::RetentionHoldPinFailed(err.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;

    let owner_ref = authority_witness.actor_ref().clone();
    let evidence_refs = authority_witness.evidence_refs().to_vec();
    let expires_at_tick = now_tick.saturating_add(hold_ttl_ticks.max(1));

    let reg = ledger
        .register_hold(
            &molten_retention_core::continuity_holds::ContinuitySnapshotHoldRequest {
                hold_name: hold_name.clone(),
                commit_ref: capsule_blob.blob_ref.clone(),
                prolly_root_ref: boundary_blob.blob_ref,
                prolly_subtree_refs: Vec::new(),
                mantle_blob_refs: vec![capsule_blob],
                retention_class: super::types::FORENSIC_CAPSULE_RETENTION_CLASS.to_owned(),
                owner_ref,
                policy_refs: parsed_policies,
                evidence_refs,
                expires_at_tick,
                authority_witness,
            },
            now_tick,
        )
        .map_err(|err| super::types::ForensicCapsuleError::RetentionHoldPinFailed(err.to_string()))?;

    Ok(super::types::ForensicCapsuleRetentionPin {
        hold_name,
        hold_ref: reg.hold_ref.into_string(),
        manifest_ref: reg.manifest_ref.into_string(),
        capsule_ref: capsule.capsule_ref.clone(),
        expires_at_tick: reg.expires_at_tick,
        is_pinned: true,
    })
}
