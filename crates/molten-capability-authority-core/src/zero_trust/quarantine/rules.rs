//! Invariant validation for auto-containment policies and protected rescue allowlist pins.

use super::*;

pub(super) fn validate_policy_invariants(
    request: &AutoContainmentPolicyRequest,
    now_secs: u64,
) -> core::result::Result<(), ContainmentWitnessError> {
    if molten_preserves_core::identity::validate_ref(&request.policy_ref).is_err() {
        return Err(ContainmentWitnessError::InvalidPolicyRef);
    }
    if !request.forbids_bpf_loader_mutation {
        return Err(ContainmentWitnessError::BpfLoaderMutationForbidden);
    }
    if request.revocation_slo_ms == 0 || request.revocation_slo_ms > MAX_CONTAINMENT_REVOCATION_SLO_MS {
        return Err(ContainmentWitnessError::InvalidRevocationSlo);
    }
    if request.expires_at_secs <= request.granted_at_secs
        || now_secs < request.granted_at_secs
        || now_secs >= request.expires_at_secs
    {
        return Err(ContainmentWitnessError::InvalidAuthorityGrantWindow);
    }
    if request.expires_at_secs.saturating_sub(request.granted_at_secs)
        > crate::zero_trust::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS
    {
        return Err(ContainmentWitnessError::AuthorityGrantTtlExceedsCeiling);
    }
    if request.is_override_builtin_rescue_requested {
        return Err(ContainmentWitnessError::ProtectedRescueInvariantViolation);
    }
    for removal in &request.requested_allowlist_removals {
        if removal_targets_protected_rescue(removal) {
            return Err(ContainmentWitnessError::ProtectedRescueInvariantViolation);
        }
    }
    debug_assert!(request.forbids_bpf_loader_mutation);
    debug_assert!(!request.is_override_builtin_rescue_requested);
    validate_pinned_rescue_digests(&request.pinned_rescue_digests)
}

fn validate_pinned_rescue_digests(
    pins: &[PinnedRescueDigestBinding],
) -> core::result::Result<(), ContainmentWitnessError> {
    let mut seen = alloc::collections::BTreeSet::new();
    for pin in pins {
        if !seen.insert(pin.rescue_id.as_str()) {
            return Err(ContainmentWitnessError::DuplicatePinnedRescueEntry);
        }
        let Some(entry) = PROTECTED_RESCUE_ALLOWLIST.iter().find(|e| e.rescue_id == pin.rescue_id) else {
            return Err(ContainmentWitnessError::UnknownOrInvalidPinnedRescueDigest);
        };
        if molten_preserves_core::identity::validate_ref(&pin.binary_digest_ref).is_err() {
            return Err(ContainmentWitnessError::UnknownOrInvalidPinnedRescueDigest);
        }
        if !is_clean_immutable_store_binary(&pin.immutable_store_path, StoreBinaryPattern {
            required_prefix: entry.required_store_prefix,
            required_suffix: entry.required_store_binary_suffix,
        }) {
            return Err(ContainmentWitnessError::ProtectedRescueInvariantViolation);
        }
    }
    for required in PROTECTED_RESCUE_ALLOWLIST {
        if !seen.contains(required.rescue_id) {
            return Err(ContainmentWitnessError::MissingPinnedRescueEntry(required.rescue_id));
        }
    }
    debug_assert_eq!(seen.len(), pins.len());
    debug_assert!(seen.len() >= PROTECTED_RESCUE_ALLOWLIST.len());
    Ok(())
}

fn removal_targets_protected_rescue(removal: &str) -> bool {
    let trimmed = removal.trim();
    if trimmed == "*" || trimmed.eq_ignore_ascii_case("all") {
        return true;
    }
    PROTECTED_RESCUE_ALLOWLIST.iter().any(|entry| {
        trimmed == entry.rescue_id
            || trimmed == entry.cgroup_prefix
            || match entry.unit_match {
                ProtectedRescueUnitMatch::Exact(name) => {
                    trimmed == name || trimmed == name.trim_end_matches(".service")
                }
                ProtectedRescueUnitMatch::Prefix(prefix) => trimmed.starts_with(prefix) || prefix.starts_with(trimmed),
            }
    })
}

struct StoreBinaryPattern<'a> {
    required_prefix: &'a str,
    required_suffix: &'a str,
}

fn is_clean_immutable_store_binary(path: &str, pattern: StoreBinaryPattern<'_>) -> bool {
    let Some(rest) = path.strip_prefix(pattern.required_prefix) else {
        return false;
    };
    let has_invalid_shape =
        rest.is_empty() || path.len() > MAX_RESCUE_STORE_PATH_BYTES || !path.ends_with(pattern.required_suffix);
    let has_forbidden_bytes = path.contains("//") || path.contains('\0') || path.bytes().any(|b| b.is_ascii_control());
    if has_invalid_shape || has_forbidden_bytes {
        return false;
    }
    rest.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}
