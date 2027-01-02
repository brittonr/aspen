//! Witness minting and receipt encoding for eBPF auto-containment policy authority admission.

use super::*;

/// Canonical Preserves receipt emitted upon verified auto-containment policy authority admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoContainmentPolicyAdmissionReceipt {
    pub schema: alloc::string::String,
    pub policy_ref: alloc::string::String,
    pub holder_ref: alloc::string::String,
    pub capability_receipt_ref: alloc::string::String,
    pub attestation_digest_ref: alloc::string::String,
    pub revocation_slo_ms: u64,
    pub expires_at_secs: u64,
    pub value: molten_preserves_core::model::PackedValue,
    pub receipt_ref: alloc::string::String,
}

/// Non-constructible proof witness certifying that an eBPF auto-containment policy update (and its
/// `pinned_rescue_digests`) was explicitly admitted by `molten-capability-authority-core` with
/// verified capability proofset + hardware attestation and satisfies
/// [`PROTECTED_RESCUE_ALLOWLIST`].
///
/// ```compile_fail
/// use molten_capability_authority_core::zero_trust::AutoContainmentPolicyWitness;
///
/// fn try_parse<T: core::str::FromStr>(raw: &str) -> Result<T, T::Err> {
///     raw.parse()
/// }
/// let _ = try_parse::<AutoContainmentPolicyWitness>("forged");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoContainmentPolicyWitness {
    policy_ref: alloc::string::String,
    holder_ref: alloc::string::String,
    capability_receipt_ref: alloc::string::String,
    attestation_digest_ref: alloc::string::String,
    is_enabled: bool,
    forbids_bpf_loader_mutation: bool,
    revocation_slo_ms: u64,
    granted_at_secs: u64,
    expires_at_secs: u64,
    pinned_rescue_digests: alloc::vec::Vec<PinnedRescueDigestBinding>,
    witness_ref: alloc::string::String,
}

impl AutoContainmentPolicyWitness {
    #[must_use]
    pub fn policy_ref(&self) -> &str {
        &self.policy_ref
    }

    #[must_use]
    pub fn holder_ref(&self) -> &str {
        &self.holder_ref
    }

    #[must_use]
    pub fn capability_receipt_ref(&self) -> &str {
        &self.capability_receipt_ref
    }

    #[must_use]
    pub fn attestation_digest_ref(&self) -> &str {
        &self.attestation_digest_ref
    }

    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    #[must_use]
    pub const fn forbids_bpf_loader_mutation(&self) -> bool {
        self.forbids_bpf_loader_mutation
    }

    #[must_use]
    pub const fn revocation_slo_ms(&self) -> u64 {
        self.revocation_slo_ms
    }

    #[must_use]
    pub const fn granted_at_secs(&self) -> u64 {
        self.granted_at_secs
    }

    #[must_use]
    pub const fn expires_at_secs(&self) -> u64 {
        self.expires_at_secs
    }

    #[must_use]
    pub fn pinned_rescue_digests(&self) -> &[PinnedRescueDigestBinding] {
        &self.pinned_rescue_digests
    }

    #[must_use]
    pub fn witness_ref(&self) -> &str {
        &self.witness_ref
    }

    #[must_use]
    pub const fn is_valid_at(&self, now_secs: u64) -> bool {
        now_secs >= self.granted_at_secs && now_secs < self.expires_at_secs
    }
}

/// Validates capability authority, hardware attestation, read-only eBPF boundary, and compile-time
/// [`PROTECTED_RESCUE_ALLOWLIST`] completeness, minting [`AutoContainmentPolicyWitness`].
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub fn admit_auto_containment_policy(
    request: &AutoContainmentPolicyRequest,
    attestation: Option<&crate::zero_trust::attestation::VerifiedHardwareAttestationWitness>,
    now_secs: u64,
) -> core::result::Result<(AutoContainmentPolicyWitness, AutoContainmentPolicyAdmissionReceipt), ContainmentWitnessError>
{
    super::rules::validate_policy_invariants(request, now_secs)?;
    if request.authority_request.ability != CONTAINMENT_POLICY_AUTHORITY_ABILITY {
        return Err(ContainmentWitnessError::WrongCapabilityAbility);
    }

    let cap_receipt = crate::credential::tokens::admit_grant(&request.authority_proofset, &request.authority_request)?;
    if cap_receipt.decision != crate::credential::tokens::DECISION_PASS {
        return Err(ContainmentWitnessError::CapabilityProofsetDenied(cap_receipt.diagnostics));
    }

    let Some(hw_witness) = attestation else {
        return Err(ContainmentWitnessError::MissingHardwareAttestationWitness);
    };
    let expected_digest = request.canonical_policy_update_digest_ref();
    if !hw_witness.matches_request_digest(&expected_digest) {
        return Err(ContainmentWitnessError::HardwareAttestationDigestMismatch);
    }
    if !hw_witness.is_fresh_at(now_secs) {
        return Err(ContainmentWitnessError::HardwareAttestationStaleOrFuture);
    }

    let value = build_admission_value(request, AdmissionRefs {
        capability_receipt_ref: &cap_receipt.receipt_ref,
        attestation_digest_ref: hw_witness.attestation_digest_ref(),
    });
    let witness_ref = molten_preserves_core::build::canonical_hash(&value);
    debug_assert_eq!(cap_receipt.decision, crate::credential::tokens::DECISION_PASS);
    debug_assert!(!witness_ref.is_empty());

    let witness = AutoContainmentPolicyWitness {
        policy_ref: request.policy_ref.clone(),
        holder_ref: request.authority_request.holder_ref.clone(),
        capability_receipt_ref: cap_receipt.receipt_ref.clone(),
        attestation_digest_ref: alloc::string::String::from(hw_witness.attestation_digest_ref()),
        is_enabled: request.is_enabled,
        forbids_bpf_loader_mutation: true,
        revocation_slo_ms: request.revocation_slo_ms,
        granted_at_secs: request.granted_at_secs,
        expires_at_secs: request.expires_at_secs,
        pinned_rescue_digests: request.pinned_rescue_digests.clone(),
        witness_ref: witness_ref.clone(),
    };
    let receipt = AutoContainmentPolicyAdmissionReceipt {
        schema: alloc::string::String::from(AUTO_CONTAINMENT_POLICY_RECEIPT_SCHEMA),
        policy_ref: request.policy_ref.clone(),
        holder_ref: request.authority_request.holder_ref.clone(),
        capability_receipt_ref: cap_receipt.receipt_ref,
        attestation_digest_ref: alloc::string::String::from(hw_witness.attestation_digest_ref()),
        revocation_slo_ms: request.revocation_slo_ms,
        expires_at_secs: request.expires_at_secs,
        value,
        receipt_ref: witness_ref,
    };
    Ok((witness, receipt))
}

struct AdmissionRefs<'a> {
    capability_receipt_ref: &'a str,
    attestation_digest_ref: &'a str,
}

fn build_admission_value(
    request: &AutoContainmentPolicyRequest,
    refs: AdmissionRefs<'_>,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("auto-containment-policy-authority-witness-v1", alloc::vec![
        molten_preserves_core::build::string(AUTO_CONTAINMENT_POLICY_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("policy-ref", alloc::vec![molten_preserves_core::build::string(
            &request.policy_ref
        )]),
        molten_preserves_core::build::record("holder-ref", alloc::vec![molten_preserves_core::build::string(
            &request.authority_request.holder_ref
        )]),
        molten_preserves_core::build::record("capability-receipt-ref", alloc::vec![
            molten_preserves_core::build::string(refs.capability_receipt_ref)
        ]),
        molten_preserves_core::build::record("attestation-digest-ref", alloc::vec![
            molten_preserves_core::build::string(refs.attestation_digest_ref)
        ]),
        molten_preserves_core::build::record("forbids-bpf-loader-mutation", alloc::vec![
            molten_preserves_core::build::true_value()
        ]),
        molten_preserves_core::build::record("revocation-slo-ms", alloc::vec![
            molten_preserves_core::build::u64_value(request.revocation_slo_ms)
        ]),
        molten_preserves_core::build::record("expires-at-secs", alloc::vec![molten_preserves_core::build::u64_value(
            request.expires_at_secs
        )]),
    ])
}
