/// Hold-name helper matching [`retain_evidence_bundle_in_ledger`] so callers can mint a
/// `RegisterHold` [`VerifiedRetentionAuthorityWitness`] scoped to the exact sealed capsule hold
/// name.
#[must_use]
pub fn evidence_bundle_hold_name(capsule_ref: &str) -> String {
    let short_suffix = capsule_ref.strip_prefix("blake3:").unwrap_or(capsule_ref);
    let prefix_len = short_suffix.len().min(16);
    format!("forensic-capsule-{}", &short_suffix[..prefix_len])
}

/// Direct `molten-retention-core` pinner registering a [`SealedEvidenceBundle`] into
/// [`ContinuityHoldLedger`] using a canonical `VerifiedRetentionAuthorityWitness` (zero
/// inverted dependency on `molten-node-host`).
///
/// # Errors
/// Returns [`EvidenceBundleError::RetentionHoldPinFailed`] if digest parsing or ledger hold
/// admission fails.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]
pub fn retain_evidence_bundle_in_ledger(
    ledger: &mut molten_retention_core::continuity_holds::ContinuityHoldLedger,
    capsule: &super::types::SealedEvidenceBundle,
    input: super::types::EvidenceBundlePinInput,
) -> Result<super::types::EvidenceBundleRetentionPin, super::types::EvidenceBundleError> {
    let super::types::EvidenceBundlePinInput {
        authority_witness,
        policy_refs,
        now_tick,
        hold_ttl_ticks,
    } = input;
    let hold_name = evidence_bundle_hold_name(&capsule.capsule_ref);
    let byte_len = u64::try_from(capsule.canonical_bytes.len()).map_err(|err| {
        super::types::EvidenceBundleError::RetentionHoldPinFailed(format!("capsule byte length overflow: {err}"))
    })?;
    let capsule_blob =
        molten_retention_core::continuity_holds::MantleCasBlobRef::parse(&capsule.capsule_ref, None, byte_len)
            .map_err(|err| super::types::EvidenceBundleError::RetentionHoldPinFailed(err.to_string()))?;
    let boundary_blob =
        molten_retention_core::continuity_holds::MantleCasBlobRef::parse(&capsule.replay_boundary_ref, None, 0)
            .map_err(|err| super::types::EvidenceBundleError::RetentionHoldPinFailed(err.to_string()))?;
    let parsed_policies = policy_refs
        .iter()
        .map(|raw| {
            molten_retention_core::continuity_holds::MantleCasBlobRef::parse(raw, None, 0)
                .map(|parsed| parsed.blob_ref)
                .map_err(|err| super::types::EvidenceBundleError::RetentionHoldPinFailed(err.to_string()))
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
        .map_err(|err| super::types::EvidenceBundleError::RetentionHoldPinFailed(err.to_string()))?;

    debug_assert!(hold_name.starts_with("forensic-capsule-"));
    debug_assert!(reg.expires_at_tick >= now_tick);
    Ok(super::types::EvidenceBundleRetentionPin {
        hold_name,
        hold_ref: reg.hold_ref.into_string(),
        manifest_ref: reg.manifest_ref.into_string(),
        capsule_ref: capsule.capsule_ref.clone(),
        expires_at_tick: reg.expires_at_tick,
        is_pinned: true,
    })
}
