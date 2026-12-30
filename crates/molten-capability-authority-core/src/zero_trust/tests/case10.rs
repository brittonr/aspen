//! Zero-Trust `t10` auto-containment policy authority witness tests.

use alloc::string::ToString;

use super::*;

fn sample_containment_request(now_secs: u64) -> AutoContainmentPolicyAuthorityRequest {
    let pins: alloc::vec::Vec<PinnedRescueDigestBinding> = PROTECTED_RESCUE_ALLOWLIST
        .iter()
        .map(|entry| PinnedRescueDigestBinding {
            rescue_id: entry.rescue_id.to_string(),
            immutable_store_path: alloc::format!(
                "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                entry.rescue_id,
                entry.required_store_binary_suffix
            ),
            binary_digest_ref: b3('4'),
        })
        .collect();
    let (proofset, cap_req) =
        sample_capability_pair(CONTAINMENT_POLICY_AUTHORITY_ABILITY, &b3('a'), &b3('b'), now_secs);

    AutoContainmentPolicyAuthorityRequest {
        policy_ref: b3('9'),
        is_enabled: true,
        forbids_bpf_loader_mutation: true,
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: alloc::vec::Vec::new(),
        pinned_rescue_digests: pins,
        revocation_slo_ms: 100,
        granted_at_secs: now_secs,
        expires_at_secs: now_secs + 600,
        authority_proofset: proofset,
        authority_request: cap_req,
    }
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn t10_auto_containment_policy_authority_witness_enforces_capability_attestation_and_rescue_allowlist() {
    let now_secs = 1_700_000_000;
    let oracle = TestHwAttestationOracle {
        is_hardware_backed: true,
        secret_tag: [0x11, 0x22, 0x33, 0x44],
    };
    let req = sample_containment_request(now_secs);
    let digest = req.canonical_policy_update_digest_ref();
    let hw_witness = oracle.mint(HardwareAttestationRootKind::Tpm2UkiSiliconToCommit, &digest, now_secs - 2, now_secs);

    // Positive: Valid capability proofset + hardware attestation + complete rescue pins mints witness.
    let (witness, receipt) =
        admit_auto_containment_policy_authority(&req, Some(&hw_witness), now_secs).expect("valid policy admits");
    assert_eq!(witness.policy_ref(), b3('9'));
    assert!(witness.forbids_bpf_loader_mutation());
    assert!(witness.is_valid_at(now_secs));
    assert_eq!(receipt.revocation_slo_ms, 100);

    // Negative 1: Attempting to strip `onixos-rescue-iroh` denies with
    // ProtectedRescueInvariantViolation!
    let mut strip_rescue = req.clone();
    strip_rescue.requested_allowlist_removals = alloc::vec!["onixos-rescue-iroh".to_string()];
    assert_eq!(
        admit_auto_containment_policy_authority(&strip_rescue, Some(&hw_witness), now_secs),
        Err(ContainmentAuthorityWitnessError::ProtectedRescueInvariantViolation)
    );

    // Negative 2: Attempting to disable `forbids_bpf_loader_mutation` denies!
    let mut mutate_bpf = req.clone();
    mutate_bpf.forbids_bpf_loader_mutation = false;
    assert_eq!(
        admit_auto_containment_policy_authority(&mutate_bpf, Some(&hw_witness), now_secs),
        Err(ContainmentAuthorityWitnessError::BpfLoaderMutationForbidden)
    );

    // Negative 3: Missing hardware attestation witness denies fail-closed!
    assert_eq!(
        admit_auto_containment_policy_authority(&req, None, now_secs),
        Err(ContainmentAuthorityWitnessError::MissingHardwareAttestationWitness)
    );

    // Negative 4: Missing a required protected rescue pinned digest denies fail-closed!
    let mut missing_pin = req.clone();
    missing_pin.pinned_rescue_digests.pop();
    assert_eq!(
        admit_auto_containment_policy_authority(&missing_pin, Some(&hw_witness), now_secs),
        Err(ContainmentAuthorityWitnessError::MissingPinnedRescueEntry("aspen-console-hardware-recovery"))
    );

    // Negative 5: Path traversal in `/nix/store/...` rescue pin denies fail-closed!
    let mut traversal_pin = req;
    traversal_pin.pinned_rescue_digests[0].immutable_store_path =
        "/nix/store/abc/../tmp/bin/onixos-rescue-iroh".to_string();
    assert_eq!(
        admit_auto_containment_policy_authority(&traversal_pin, Some(&hw_witness), now_secs),
        Err(ContainmentAuthorityWitnessError::ProtectedRescueInvariantViolation)
    );
}
