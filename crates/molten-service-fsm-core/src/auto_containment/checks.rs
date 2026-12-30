//! Path, digest, allowlist, and authority validation helpers for eBPF auto-containment.

pub(super) fn validate_pinned_rescue_digests(
    pins: &[super::allowlist::PinnedRescueBinaryDigest],
) -> Result<(), super::model::ContainmentPolicyError> {
    let mut seen = alloc::collections::BTreeSet::new();
    for pin in pins {
        if !seen.insert(pin.rescue_id.as_str()) {
            return Err(super::model::ContainmentPolicyError::DuplicatePinnedRescueEntry);
        }
        let Some(entry) = super::allowlist::PROTECTED_RESCUE_ALLOWLIST.iter().find(|e| e.rescue_id == pin.rescue_id)
        else {
            return Err(super::model::ContainmentPolicyError::InvalidPinnedRescueDigest);
        };
        if !is_canonical_blake3_ref(&pin.binary_digest_ref) {
            return Err(super::model::ContainmentPolicyError::InvalidPinnedRescueDigest);
        }
        if !is_verified_immutable_store_binary(
            &pin.immutable_store_path,
            entry.required_store_prefix,
            entry.required_store_binary_suffix,
        ) {
            return Err(super::model::ContainmentPolicyError::ProtectedRescueInvariantViolation);
        }
    }
    for required in super::allowlist::PROTECTED_RESCUE_ALLOWLIST {
        if !seen.contains(required.rescue_id) {
            return Err(super::model::ContainmentPolicyError::MissingPinnedRescueEntry);
        }
    }
    Ok(())
}

pub(super) fn removal_targets_protected_rescue(removal: &str) -> bool {
    let trimmed = removal.trim();
    if trimmed == "*" || trimmed.eq_ignore_ascii_case("all") {
        return true;
    }
    super::allowlist::PROTECTED_RESCUE_ALLOWLIST.iter().any(|entry| {
        trimmed == entry.rescue_id
            || trimmed == entry.cgroup_prefix
            || match entry.unit_match {
                super::allowlist::ProtectedUnitMatch::Exact(name) => {
                    trimmed == name || trimmed == name.trim_end_matches(".service")
                }
                super::allowlist::ProtectedUnitMatch::Prefix(prefix) => {
                    trimmed.starts_with(prefix) || prefix.starts_with(trimmed)
                }
            }
    })
}

pub(super) fn validate_observation_bounds(
    obs: &super::model::EbpfContainmentObservation,
) -> Result<(), super::model::ContainmentPolicyError> {
    if !is_canonical_blake3_ref(&obs.window_ref)
        || obs.unit_name.is_empty()
        || (obs.unit_name.len() as u64) > super::allowlist::MAX_CONTAINMENT_TEXT_BYTES
        || obs.cgroup_path.is_empty()
        || (obs.cgroup_path.len() as u64) > super::allowlist::MAX_CONTAINMENT_TEXT_BYTES
        || obs.executable_path.is_empty()
        || (obs.executable_path.len() as u64) > super::allowlist::MAX_CONTAINMENT_TEXT_BYTES
    {
        return Err(super::model::ContainmentPolicyError::InvalidObservationRef);
    }
    if (obs.active_lease_refs.len() as u64) > super::allowlist::MAX_CONTAINMENT_REFS
        || (obs.active_session_refs.len() as u64) > super::allowlist::MAX_CONTAINMENT_REFS
        || (obs.active_stream_refs.len() as u64) > super::allowlist::MAX_CONTAINMENT_REFS
        || (obs.active_assertion_refs.len() as u64) > super::allowlist::MAX_CONTAINMENT_REFS
    {
        return Err(super::model::ContainmentPolicyError::ObservationCollectionLimitExceeded);
    }
    Ok(())
}

pub(super) fn classify_anomaly(
    policy: &super::model::AdmittedAutoContainmentPolicy,
    obs: &super::model::EbpfContainmentObservation,
) -> Option<super::model::EbpfContainmentTriggerKind> {
    let is_in_nix_store = is_clean_immutable_store_path(&obs.executable_path, super::allowlist::NIX_STORE_PREFIX);
    let is_in_mantle_store = policy.allow_mantle_store_prefix
        && is_clean_immutable_store_path(&obs.executable_path, super::allowlist::MANTLE_STORE_PREFIX);
    if !is_in_nix_store && !is_in_mantle_store {
        return Some(super::model::EbpfContainmentTriggerKind::NonStoreExecve);
    }
    if let (Some(expected), Some(observed)) =
        (obs.expected_binary_digest_ref.as_deref(), obs.observed_binary_digest_ref.as_deref())
        && (!is_canonical_blake3_ref(observed) || expected != observed)
    {
        return Some(super::model::EbpfContainmentTriggerKind::TamperedUnitDigestMismatch);
    }
    if obs.is_anomaly_flagged {
        return Some(super::model::EbpfContainmentTriggerKind::TamperedUnitDigestMismatch);
    }
    None
}

pub(super) fn check_containment_authority(
    authority: Option<&super::model::ContainmentAuthorityGrant>,
    now_tick: u64,
) -> Option<super::model::ContainmentAuditReason> {
    let Some(grant) = authority else {
        return Some(super::model::ContainmentAuditReason::MissingContainmentAuthority);
    };
    if !grant.is_explicit_containment_authority || !is_canonical_blake3_ref(&grant.authority_ref) {
        return Some(super::model::ContainmentAuditReason::MissingContainmentAuthority);
    }
    if !grant.forbids_bpf_loader_mutation {
        return Some(super::model::ContainmentAuditReason::BpfLoaderMutationForbidden);
    }
    if now_tick < grant.granted_at_tick || now_tick >= grant.expires_at_tick {
        return Some(super::model::ContainmentAuditReason::ExpiredContainmentAuthority);
    }
    None
}

pub(super) fn unit_matches(matcher: super::allowlist::ProtectedUnitMatch, unit_name: &str) -> bool {
    match matcher {
        super::allowlist::ProtectedUnitMatch::Exact(exact) => unit_name == exact,
        super::allowlist::ProtectedUnitMatch::Prefix(prefix) => unit_name.starts_with(prefix),
    }
}

pub(super) fn cgroup_matches_prefix(cgroup_path: &str, prefix: &str) -> bool {
    if cgroup_path == prefix {
        return true;
    }
    let Some(rest) = cgroup_path.strip_prefix(prefix) else {
        return false;
    };
    rest.starts_with('/')
}

pub(super) fn is_verified_immutable_store_binary(path: &str, required_prefix: &str, required_suffix: &str) -> bool {
    is_clean_immutable_store_path(path, required_prefix) && path.ends_with(required_suffix)
}

pub(super) fn is_clean_immutable_store_path(path: &str, required_prefix: &str) -> bool {
    let Some(rest) = path.strip_prefix(required_prefix) else {
        return false;
    };
    if rest.is_empty()
        || (path.len() as u64) > super::allowlist::MAX_CONTAINMENT_TEXT_BYTES
        || path.contains("//")
        || path.contains('\0')
        || path.bytes().any(|b| b.is_ascii_control())
    {
        return false;
    }
    let mut has_store_entry = false;
    for segment in rest.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return false;
        }
        has_store_entry = true;
    }
    has_store_entry
}

pub(super) fn is_canonical_blake3_ref(reference: &str) -> bool {
    let Some(hex) = reference.strip_prefix(super::allowlist::BLAKE3_PREFIX) else {
        return false;
    };
    hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
