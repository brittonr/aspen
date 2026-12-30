use molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus;
use molten_service_fsm_core::auto_containment::MAX_CONTAINMENT_REVOCATION_SLO_MS;
use molten_service_fsm_core::auto_containment::match_verified_protected_rescue;
use preserves::IOValue;

use super::types::EBPF_CONFIDENTIALITY_CONTRACT_REF;
use super::types::ForensicCapsuleError;
use super::types::ForensicCapsuleSealInput;
use super::types::ForensicRetentionPinPort;
use super::types::PinnedReplayCompleteForensicCapsule;
use super::types::REPLAY_COMPLETE_FORENSIC_CAPSULE_LABEL;
use super::types::REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA;
use super::types::SealedForensicCapsule;
use super::verify::validate_redacted_field;
use super::verify::validate_ref;

const FORENSIC_REPLAY_BOUNDARY_LABEL: &str = "forensic-replay-boundary-v1";

/// Validate a [`ForensicCapsuleSealInput`], enforce redaction and digest-pinned protected-rescue
/// invariants via `molten_service_fsm_core::auto_containment::match_verified_protected_rescue`,
/// and seal a deterministic canonical Preserves `ReplayComplete` forensic capsule.
///
/// Only verified, digest-pinned protected rescue binaries are refused capture
/// (`ProtectedRescueTargetForbidden`). An attacker naming a transient unit `getty@ttyX` or
/// `serial-getty@x` without the pinned `/nix/store/...` path & digest CANNOT evade forensic
/// capture.
///
/// # Errors
/// Returns exact [`ForensicCapsuleError`] variants fail-closed on verified protected rescue
/// targets, secret/cmdline leaks, incomplete eBPF windows, BPF loader mutation, SLO violation, or
/// invalid digests.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub fn seal_redacted_forensic_capsule(
    input: &ForensicCapsuleSealInput<'_>,
) -> Result<SealedForensicCapsule, ForensicCapsuleError> {
    validate_seal_input(input)?;
    let unit = validate_redacted_field("target_unit", &input.plan.target_unit)?;
    let cgroup = validate_redacted_field("target_cgroup", &input.plan.target_cgroup)?;
    let trigger_class = input.plan.trigger_kind.as_str().to_owned();
    let replay_boundary_ref = compute_replay_boundary_ref(input)?;

    let canonical_value = build_capsule_record(input, &unit, &cgroup, &replay_boundary_ref);
    let canonical_bytes = molten_preserves_shell::canonical_bytes(&canonical_value)
        .map_err(|err| ForensicCapsuleError::MalformedCapsule(err.to_string()))?;
    let capsule_ref = molten_preserves_shell::canonical_hash(&canonical_value)
        .map_err(|err| ForensicCapsuleError::MalformedCapsule(err.to_string()))?;

    Ok(SealedForensicCapsule {
        schema: REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA.to_owned(),
        capsule_ref,
        replay_boundary_ref,
        trigger_window_ref: input.observation.window_ref.clone(),
        plan_ref: input.plan.plan_ref.clone(),
        redacted_unit_name: unit,
        redacted_cgroup_class: cgroup,
        trigger_class,
        observed_digest_ref: input.observation.observed_binary_digest_ref.clone(),
        expected_digest_ref: input.observation.expected_binary_digest_ref.clone(),
        revocation_receipt_ref: input.revocation_receipt_ref.to_owned(),
        confidentiality_contract_ref: EBPF_CONFIDENTIALITY_CONTRACT_REF.to_owned(),
        contains_raw_secrets_or_cmdline: false,
        canonical_bytes,
        canonical_value,
    })
}

fn validate_seal_input(input: &ForensicCapsuleSealInput<'_>) -> Result<(), ForensicCapsuleError> {
    if let Some(protected) = match_verified_protected_rescue(input.policy, input.observation) {
        return Err(ForensicCapsuleError::ProtectedRescueTargetForbidden {
            rescue_id: protected.rescue_id,
        });
    }
    if input.observation.window_status != EbpfObservationWindowStatus::Complete {
        return Err(ForensicCapsuleError::IncompleteObservationWindow);
    }
    if input.mutated_bpf_loader_state || !input.plan.forbids_bpf_loader_mutation {
        return Err(ForensicCapsuleError::BpfLoaderMutationDetected);
    }
    if input.observed_revocation_ms > MAX_CONTAINMENT_REVOCATION_SLO_MS {
        return Err(ForensicCapsuleError::RevocationSloExceeded {
            observed_ms: input.observed_revocation_ms,
            limit_ms: MAX_CONTAINMENT_REVOCATION_SLO_MS,
        });
    }
    validate_ref("window_ref", &input.observation.window_ref)?;
    validate_ref("plan_ref", &input.plan.plan_ref)?;
    validate_ref("revocation_receipt_ref", input.revocation_receipt_ref)?;
    if let Some(obs) = &input.observation.observed_binary_digest_ref {
        validate_ref("observed_digest_ref", obs)?;
    }
    if let Some(exp) = &input.observation.expected_binary_digest_ref {
        validate_ref("expected_digest_ref", exp)?;
    }
    Ok(())
}

fn compute_replay_boundary_ref(input: &ForensicCapsuleSealInput<'_>) -> Result<String, ForensicCapsuleError> {
    let replay_boundary_value = molten_preserves_shell::record(FORENSIC_REPLAY_BOUNDARY_LABEL, vec![
        molten_preserves_shell::string(REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA),
        molten_preserves_shell::string(&input.observation.window_ref),
        molten_preserves_shell::string(&input.plan.plan_ref),
        molten_preserves_shell::string(input.revocation_receipt_ref),
    ]);
    molten_preserves_shell::canonical_hash(&replay_boundary_value)
        .map_err(|err| ForensicCapsuleError::MalformedCapsule(err.to_string()))
}

fn build_capsule_record(
    input: &ForensicCapsuleSealInput<'_>,
    unit: &str,
    cgroup: &str,
    replay_boundary_ref: &str,
) -> IOValue {
    let observed_str = input.observation.observed_binary_digest_ref.as_deref().unwrap_or("none");
    let expected_str = input.observation.expected_binary_digest_ref.as_deref().unwrap_or("none");
    molten_preserves_shell::record(REPLAY_COMPLETE_FORENSIC_CAPSULE_LABEL, vec![
        molten_preserves_shell::string(REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA),
        molten_preserves_shell::string(&input.observation.window_ref),
        molten_preserves_shell::string(&input.plan.plan_ref),
        molten_preserves_shell::string(unit),
        molten_preserves_shell::string(cgroup),
        molten_preserves_shell::string(input.plan.trigger_kind.as_str()),
        molten_preserves_shell::string(observed_str),
        molten_preserves_shell::string(expected_str),
        molten_preserves_shell::string(input.revocation_receipt_ref),
        molten_preserves_shell::string(replay_boundary_ref),
        molten_preserves_shell::string(EBPF_CONFIDENTIALITY_CONTRACT_REF),
        IOValue::new(false),
        molten_preserves_shell::u64_value(input.observed_revocation_ms),
    ])
}

/// Seal a redacted `ReplayComplete` forensic capsule and pin it via `pin_port`.
///
/// # Errors
/// Returns exact [`ForensicCapsuleError`] variants on validation or pinning failure.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
pub fn capture_and_pin_forensic_capsule(
    input: &ForensicCapsuleSealInput<'_>,
    pin_port: &mut dyn ForensicRetentionPinPort,
    now_tick: u64,
    hold_ttl_ticks: u64,
) -> Result<PinnedReplayCompleteForensicCapsule, ForensicCapsuleError> {
    let capsule = seal_redacted_forensic_capsule(input)?;
    let retention_pin = pin_port.pin_forensic_capsule(&capsule, now_tick, hold_ttl_ticks)?;
    if !retention_pin.is_pinned {
        return Err(ForensicCapsuleError::RetentionHoldPinFailed(String::from(
            "retention pinner returned unpinned receipt",
        )));
    }
    Ok(PinnedReplayCompleteForensicCapsule { capsule, retention_pin })
}
