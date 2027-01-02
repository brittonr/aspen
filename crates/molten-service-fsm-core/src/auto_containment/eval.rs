//! Pure `#![no_std]` policy update admission, protected rescue matching, and containment planning.

use alloc::string::ToString;

fn field_string(
    label: molten_preserves_core::view::FieldLabel<'_>,
    value: &str,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label.as_str(), alloc::vec![molten_preserves_core::build::string(value)])
}

/// Validate a runtime auto-containment policy update fail-closed.
///
/// Any attempt to override, empty, or strip ANY entry of
/// [`super::allowlist::PROTECTED_RESCUE_ALLOWLIST`] or omit its pinned immutable `/nix/store/...`
/// digest denies fail-closed with
/// [`super::model::ContainmentPolicyError::ProtectedRescueInvariantViolation`].
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub fn validate_auto_containment_policy_update(
    update: &super::model::AutoContainmentPolicyUpdate,
) -> Result<super::model::AdmittedAutoContainmentPolicy, super::model::ContainmentPolicyError> {
    if !super::checks::is_canonical_blake3_ref(&update.policy_ref)
        || !super::checks::is_canonical_blake3_ref(&update.policy_authority_ref)
    {
        return Err(super::model::ContainmentPolicyError::InvalidPolicyRef);
    }
    if update.revocation_slo_ms == 0 || update.revocation_slo_ms > super::allowlist::MAX_CONTAINMENT_REVOCATION_SLO_MS {
        return Err(super::model::ContainmentPolicyError::InvalidRevocationSlo);
    }
    if update.is_override_builtin_rescue_requested {
        return Err(super::model::ContainmentPolicyError::ProtectedRescueInvariantViolation);
    }
    for removal in &update.requested_allowlist_removals {
        if super::checks::removal_targets_protected_rescue(removal) {
            return Err(super::model::ContainmentPolicyError::ProtectedRescueInvariantViolation);
        }
    }
    super::checks::validate_pinned_rescue_digests(&update.pinned_rescue_digests)?;
    debug_assert!(!update.is_override_builtin_rescue_requested);
    debug_assert!(update.revocation_slo_ms > 0);
    Ok(super::model::AdmittedAutoContainmentPolicy {
        policy_ref: update.policy_ref.clone(),
        is_enabled: update.is_enabled,
        pinned_rescue_digests: update.pinned_rescue_digests.clone(),
        allow_mantle_store_prefix: update.allow_mantle_store_prefix,
        revocation_slo_ms: update.revocation_slo_ms,
    })
}

/// Match an observation strictly against [`super::allowlist::PROTECTED_RESCUE_ALLOWLIST`] using
/// ONLY immutable `/nix/store/...` path + verified BLAKE3 digest + systemd unit/cgroup (NEVER
/// `spoofable_comm` or bare basename).
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
#[must_use]
pub fn match_verified_protected_rescue(
    policy: &super::model::AdmittedAutoContainmentPolicy,
    observation: &super::model::EbpfContainmentObservation,
) -> Option<&'static super::allowlist::ProtectedRescueEntry> {
    let observed_digest = observation.observed_binary_digest_ref.as_deref()?;
    if !super::checks::is_canonical_blake3_ref(observed_digest) {
        return None;
    }
    if let Some(expected_digest) = observation.expected_binary_digest_ref.as_deref()
        && expected_digest != observed_digest
    {
        return None;
    }

    for entry in super::allowlist::PROTECTED_RESCUE_ALLOWLIST {
        if !super::checks::unit_matches(entry.unit_match, &observation.unit_name) {
            continue;
        }
        if !super::checks::cgroup_matches_prefix(super::checks::CgroupPrefixCheck {
            cgroup_path: &observation.cgroup_path,
            prefix: entry.cgroup_prefix,
        }) {
            continue;
        }
        if !super::checks::is_verified_immutable_store_binary(super::checks::StoreBinaryCheck {
            path: &observation.executable_path,
            required_prefix: entry.required_store_prefix,
            required_suffix: entry.required_store_binary_suffix,
        }) {
            continue;
        }
        let Some(pinned) = policy.pinned_rescue_digests.iter().find(|pin| pin.rescue_id == entry.rescue_id) else {
            continue;
        };
        if pinned.immutable_store_path == observation.executable_path && pinned.binary_digest_ref == observed_digest {
            debug_assert!(super::checks::is_canonical_blake3_ref(observed_digest));
            debug_assert_eq!(pinned.rescue_id, entry.rescue_id);
            return Some(entry);
        }
    }
    None
}

/// Pure `#![no_std]` eBPF auto-containment policy evaluation.
///
/// Evaluation order enforces:
/// 1. Verified [`super::allowlist::PROTECTED_RESCUE_ALLOWLIST`] match -> unconditional
///    [`super::model::ContainmentDecision::ProtectedRescueExempt`] (ZERO quarantine/revocation).
/// 2. Partial or corrupt observation window ->
///    [`super::model::ContainmentDecision::AuditOnlyDenial`].
/// 3. Non-`/nix/store` `execve` (including traversal attempts) or digest mismatch -> trigger.
/// 4. Missing, expired, or BPF-mutating [`super::model::ContainmentAuthorityGrant`] ->
///    [`super::model::ContainmentDecision::AuditOnlyDenial`].
/// 5. Otherwise emit [`super::model::ContainmentDecision::QuarantineAndRevoke`] with canonical
///    `plan_ref`.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub fn evaluate_ebpf_containment(
    policy: &super::model::AdmittedAutoContainmentPolicy,
    authority: Option<&super::model::ContainmentAuthorityGrant>,
    observation: &super::model::EbpfContainmentObservation,
    now_tick: u64,
) -> Result<super::model::ContainmentDecision, super::model::ContainmentPolicyError> {
    super::checks::validate_observation_bounds(observation)?;

    if let Some(protected) = match_verified_protected_rescue(policy, observation) {
        return Ok(super::model::ContainmentDecision::ProtectedRescueExempt {
            rescue_id: protected.rescue_id,
            critical_alert_code: protected.critical_alert_code,
            allow_readonly_forensic_capture: true,
        });
    }

    match observation.window_status {
        super::model::EbpfObservationWindowStatus::PartialLossy
        | super::model::EbpfObservationWindowStatus::Corrupt => {
            return Ok(super::model::ContainmentDecision::AuditOnlyDenial {
                reason: super::model::ContainmentAuditReason::PartialOrCorruptWindow,
                trigger_kind: None,
            });
        }
        super::model::EbpfObservationWindowStatus::Complete => {}
    }

    let Some(trigger_kind) = super::checks::classify_anomaly(policy, observation) else {
        return Ok(super::model::ContainmentDecision::NoActionBenign);
    };

    if !policy.is_enabled {
        return Ok(super::model::ContainmentDecision::AuditOnlyDenial {
            reason: super::model::ContainmentAuditReason::PolicyDisabled,
            trigger_kind: Some(trigger_kind),
        });
    }

    if let Some(audit_reason) = super::checks::check_containment_authority(authority, now_tick) {
        return Ok(super::model::ContainmentDecision::AuditOnlyDenial {
            reason: audit_reason,
            trigger_kind: Some(trigger_kind),
        });
    }

    let Some(grant) = authority else {
        return Ok(super::model::ContainmentDecision::AuditOnlyDenial {
            reason: super::model::ContainmentAuditReason::MissingContainmentAuthority,
            trigger_kind: Some(trigger_kind),
        });
    };

    let plan = build_action_plan(policy, grant, observation, trigger_kind);
    debug_assert!(policy.is_enabled);
    debug_assert!(!plan.plan_ref.is_empty());
    Ok(super::model::ContainmentDecision::QuarantineAndRevoke(alloc::boxed::Box::new(plan)))
}

fn build_action_plan(
    policy: &super::model::AdmittedAutoContainmentPolicy,
    grant: &super::model::ContainmentAuthorityGrant,
    obs: &super::model::EbpfContainmentObservation,
    trigger_kind: super::model::EbpfContainmentTriggerKind,
) -> super::model::ContainmentActionPlan {
    let label = molten_preserves_core::view::FieldLabel;
    let canonical_value = molten_preserves_core::build::record("ebpf-auto-containment-plan-v1", alloc::vec![
        molten_preserves_core::build::string(super::allowlist::CONTAINMENT_ACTION_PLAN_SCHEMA),
        field_string(label("policy"), &policy.policy_ref),
        field_string(label("authority"), &grant.authority_ref),
        field_string(label("window"), &obs.window_ref),
        field_string(label("unit"), &obs.unit_name),
        field_string(label("cgroup"), &obs.cgroup_path),
        field_string(label("trigger"), trigger_kind.as_str()),
    ]);
    let plan_ref = molten_preserves_core::build::canonical_hash(&canonical_value);
    debug_assert!(!plan_ref.is_empty());
    debug_assert!(policy.revocation_slo_ms > 0);
    super::model::ContainmentActionPlan {
        schema: super::allowlist::CONTAINMENT_ACTION_PLAN_SCHEMA.to_string(),
        target_unit: obs.unit_name.clone(),
        target_cgroup: obs.cgroup_path.clone(),
        trigger_kind,
        authority_ref: grant.authority_ref.clone(),
        window_ref: obs.window_ref.clone(),
        revoke_lease_refs: obs.active_lease_refs.clone(),
        revoke_session_refs: obs.active_session_refs.clone(),
        fence_stream_refs: obs.active_stream_refs.clone(),
        retract_assertion_refs: obs.active_assertion_refs.clone(),
        revocation_slo_ms: policy.revocation_slo_ms,
        requires_replay_complete_capsule: true,
        forbids_bpf_loader_mutation: true,
        plan_ref,
    }
}
