//! Identity and plan admission for external live reliability evidence.

/// The absolute envelope comes from the register profile admission caps, so the importer admits
/// every profile admission accepts. Values outside it deny as `Bounds` before any identity
/// comparison; a per-run bound above the admitted profile's own bound denies as `Identity`.
// r[impl molten.testing.live_reliability_import_bounds]
pub(super) fn validate_identity(expected: &super::Expected, evidence: &super::Observed) -> Result<(), super::Issue> {
    if !within_admission_caps(expected) || evidence.faults.len() > MAX_FAULT_OBSERVATIONS {
        return Err(super::Issue::Bounds);
    }
    let profile = expected.admitted.profile();
    let is_bounds_exceeded = expected.max_events as u64 > u64::from(profile.evidence.max_events)
        || expected.max_witness_bytes as u64 > profile.evidence.max_bytes
        || expected.max_recovery_ms > profile.recovery.timeout_ms;
    let is_profile_refs_mismatch = expected.identities.get("generator") != Some(&profile.generator_ref)
        || expected.identities.get("adapter") != Some(&profile.adapter_ref)
        || expected.identities.get("model") != Some(&profile.model_ref);
    if expected.endpoints != profile.endpoints.iter().cloned().collect()
        || is_bounds_exceeded
        || is_profile_refs_mismatch
    {
        return Err(super::Issue::Identity);
    }
    let is_identity_set_invalid = expected.identities != evidence.identities
        || expected.identities.len() > 32
        || super::IDENTITIES
            .iter()
            .any(|key| !expected.identities.get(*key).is_some_and(|v| crate::live_reliability::checker::reference(v)));
    let is_profile_or_plan_mismatch = evidence.profile_ref != expected.admitted.profile_ref()
        || expected.identities.get("profile") != Some(&evidence.profile_ref)
        || expected.identities.get("plan") != Some(&evidence.plan_ref);
    if is_identity_set_invalid || is_profile_or_plan_mismatch {
        return Err(super::Issue::Identity);
    }
    let plan = serde_json::to_value(&expected.plan).map_err(|_| super::Issue::Plan)?;
    if crate::live_reliability::checker::canonical_ref(&plan).map_err(|_| super::Issue::Plan)? != evidence.plan_ref {
        return Err(super::Issue::Plan);
    }
    debug_assert_eq!(expected.identities, evidence.identities);
    debug_assert_eq!(evidence.profile_ref, expected.admitted.profile_ref());
    Ok(())
}

/// Most fault observations one run may carry.
const MAX_FAULT_OBSERVATIONS: usize = 64;

fn within_admission_caps(expected: &super::Expected) -> bool {
    (1..=u64::from(molten_reliability_model_core::profile::MAX_EVIDENCE_EVENTS)).contains(&(expected.max_events as u64))
        && (1..=molten_reliability_model_core::profile::MAX_EVIDENCE_BYTES)
            .contains(&(expected.max_witness_bytes as u64))
        && (1..=molten_reliability_model_core::profile::MAX_RECOVERY_TIMEOUT_MS).contains(&expected.max_recovery_ms)
        && (1..=molten_reliability_model_core::profile::MAX_ENDPOINTS).contains(&expected.endpoints.len())
}
