//! Fail-closed Silicon-to-Commit UKI + GF(256) threshold KEK unseal gate.

use super::proof::*;
use super::*;

/// Fail-closed Silicon-to-Commit unseal gate:
/// 1. Requires `measured_uki_blake3` to match an approved UKI digest for `machine_id` (even if
///    `policy.require_uki_attestation` is `false`, unenrolled machines fail closed here).
/// 2. Requires `>= k` valid GF(256) Shamir shares reconstructing the verified Cluster KEK.
/// 3. Unseals and verifies all bound signer envelopes (`MantleEd25519Quorum`, `NobleLmsHss`,
///    `LatticeUcan`) and returns `UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED`.
///
/// # Errors
/// Returns [`SiliconToCommitFailure`] with `UkiThresholdStatus::UnapprovedUkiRejected` or
/// `UkiThresholdStatus::InsufficientThresholdShares` and a zero-plaintext audit receipt on any
/// failure.
pub fn unseal_silicon_to_commit_signers(
    request: &SiliconToCommitUnsealRequest<'_>,
) -> core::result::Result<SiliconToCommitUnsealOutcome, SiliconToCommitFailure> {
    let observed_k = request.shares.first().map_or(crate::threshold::MIN_THRESHOLD_K, |share| share.threshold_k);
    let verified_uki = verify_uki_gate(request, observed_k)?;
    let cluster_kek = reconstruct_kek_gate(request, observed_k, verified_uki.as_str())?;
    let kek_commitment = crate::threshold::compute_kek_commitment(cluster_kek.as_bytes());
    let kek_commitment_hex = crate::identity::encoding::encode_lower_hex(&kek_commitment);

    let (unsealed_signers, signer_bindings) =
        open_bound_envelopes(request, observed_k, &cluster_kek, VerifiedUnsealContext {
            verified_uki: verified_uki.as_str(),
            kek_commitment_hex: &kek_commitment_hex,
        })?;

    let receipt = build_receipt(ReceiptBuildInput {
        status: UkiThresholdStatus::UnsealedAttested,
        machine_id: request.machine_id,
        uki_generation_id: request.uki_generation_id,
        measured_uki_blake3: Some(alloc::string::String::from(verified_uki.as_str())),
        threshold_k: observed_k,
        shares_presented: request.shares.len(),
        kek_commitment_hex: Some(kek_commitment_hex),
        signer_bindings,
    });

    debug_assert_eq!(unsealed_signers.len(), request.envelopes.len());
    debug_assert!(receipt.status.is_unsealed_attested());
    Ok(SiliconToCommitUnsealOutcome {
        status: UkiThresholdStatus::UnsealedAttested,
        receipt,
        unsealed_signers,
    })
}

fn verify_uki_gate(
    request: &SiliconToCommitUnsealRequest<'_>,
    observed_k: u8,
) -> core::result::Result<crate::uki_attest::ApprovedUkiHash, SiliconToCommitFailure> {
    match request.policy.verify(request.machine_id, request.measured_uki_blake3) {
        Ok(crate::uki_attest::UkiAttestationOutcome::Verified { measured_uki_blake3 }) => Ok(measured_uki_blake3),
        Ok(crate::uki_attest::UkiAttestationOutcome::NotRequired) => {
            let denial = crate::uki_attest::UkiAttestationDenial::NoApprovedUkiForMachine {
                machine: alloc::string::String::from(request.machine_id),
            };
            Err(fail_unseal(request, observed_k, FailureDetail {
                status: UkiThresholdStatus::UnapprovedUkiRejected,
                measured_uki_blake3: request.measured_uki_blake3.map(alloc::string::String::from),
                kek_commitment_hex: None,
                reason: alloc::format!("silicon-to-commit requires enrolled UKI approval: {denial}"),
                uki_denial: Some(denial),
                threshold_error: None,
            }))
        }
        Err(denial) => Err(fail_unseal(request, observed_k, FailureDetail {
            status: UkiThresholdStatus::UnapprovedUkiRejected,
            measured_uki_blake3: request.measured_uki_blake3.map(alloc::string::String::from),
            kek_commitment_hex: None,
            reason: alloc::format!("measured UKI rejected: {denial}"),
            uki_denial: Some(denial),
            threshold_error: None,
        })),
    }
}

fn reconstruct_kek_gate(
    request: &SiliconToCommitUnsealRequest<'_>,
    observed_k: u8,
    verified_uki: &str,
) -> core::result::Result<crate::policy::ClusterKek, SiliconToCommitFailure> {
    crate::threshold::combine_cluster_kek(request.shares).map_err(|threshold_err| {
        fail_unseal(request, observed_k, FailureDetail {
            status: UkiThresholdStatus::InsufficientThresholdShares,
            measured_uki_blake3: Some(alloc::string::String::from(verified_uki)),
            kek_commitment_hex: None,
            reason: alloc::format!("GF(256) threshold KEK unseal failed: {threshold_err}"),
            uki_denial: None,
            threshold_error: Some(threshold_err),
        })
    })
}

#[derive(Clone, Copy)]
struct VerifiedUnsealContext<'a> {
    verified_uki: &'a str,
    kek_commitment_hex: &'a str,
}

fn open_bound_envelopes(
    request: &SiliconToCommitUnsealRequest<'_>,
    observed_k: u8,
    cluster_kek: &crate::policy::ClusterKek,
    ctx: VerifiedUnsealContext<'_>,
) -> core::result::Result<
    (alloc::vec::Vec<UnsealedSignerKey>, alloc::vec::Vec<SignerBindingReceipt>),
    SiliconToCommitFailure,
> {
    let envelope_fail = |reason: alloc::string::String| {
        fail_unseal(request, observed_k, FailureDetail {
            status: UkiThresholdStatus::InsufficientThresholdShares,
            measured_uki_blake3: Some(alloc::string::String::from(ctx.verified_uki)),
            kek_commitment_hex: Some(alloc::string::String::from(ctx.kek_commitment_hex)),
            reason,
            uki_denial: None,
            threshold_error: None,
        })
    };

    if request.envelopes.is_empty() || request.envelopes.len() > MAX_BOUND_SIGNERS {
        return Err(envelope_fail(alloc::format!(
            "bound signer envelope count {} must be in 1..={MAX_BOUND_SIGNERS}",
            request.envelopes.len()
        )));
    }

    let mut seen_ids = alloc::collections::BTreeSet::new();
    let mut unsealed_signers = alloc::vec::Vec::with_capacity(request.envelopes.len());
    let mut signer_bindings = alloc::vec::Vec::with_capacity(request.envelopes.len());

    for envelope in request.envelopes {
        if let Err(err) = envelope.validate() {
            return Err(envelope_fail(alloc::format!("invalid signer envelope `{}`: {err}", envelope.signer_id)));
        }
        if !seen_ids.insert(envelope.signer_id.as_str()) {
            return Err(envelope_fail(alloc::format!("duplicate bound signer_id `{}`", envelope.signer_id)));
        }
        let (unsealed, binding) = open_single_envelope(envelope, cluster_kek, ctx).map_err(&envelope_fail)?;
        signer_bindings.push(binding);
        unsealed_signers.push(unsealed);
    }

    debug_assert_eq!(unsealed_signers.len(), request.envelopes.len());
    debug_assert_eq!(signer_bindings.len(), unsealed_signers.len());
    Ok((unsealed_signers, signer_bindings))
}

fn open_single_envelope(
    envelope: &BoundSignerEnvelope,
    cluster_kek: &crate::policy::ClusterKek,
    ctx: VerifiedUnsealContext<'_>,
) -> core::result::Result<(UnsealedSignerKey, SignerBindingReceipt), alloc::string::String> {
    let plaintext = crate::crypto::open_secret(cluster_kek, &envelope.secret_id, &envelope.sealed_key_material)
        .map_err(|err| alloc::format!("failed to open signer `{}` with threshold KEK: {err}", envelope.signer_id))?;

    let recomputed_commitment =
        compute_signer_key_commitment_hex(&envelope.signer_id, &envelope.suite, plaintext.as_bytes());
    if !crate::identity::encoding::ct_eq_str([&recomputed_commitment, &envelope.key_commitment_hex]) {
        return Err(alloc::format!("signer `{}` key commitment mismatch after KEK unseal", envelope.signer_id));
    }

    let key_binding_digest = compute_signer_binding_digest(SignerBindingInput {
        uki_blake3: ctx.verified_uki,
        kek_commitment_hex: ctx.kek_commitment_hex,
        signer_id: &envelope.signer_id,
        suite: &envelope.suite,
        key_commitment_hex: &envelope.key_commitment_hex,
    });

    let binding = SignerBindingReceipt {
        signer_id: envelope.signer_id.clone(),
        suite_kind: alloc::string::String::from(envelope.suite.kind_label()),
        key_commitment_hex: envelope.key_commitment_hex.clone(),
        key_binding_digest: key_binding_digest.clone(),
    };
    let unsealed = UnsealedSignerKey {
        signer_id: envelope.signer_id.clone(),
        suite: envelope.suite.clone(),
        key_material: plaintext,
        key_binding_digest,
    };
    debug_assert_eq!(binding.signer_id, unsealed.signer_id);
    debug_assert_eq!(binding.key_binding_digest, unsealed.key_binding_digest);
    Ok((unsealed, binding))
}

struct FailureDetail {
    status: UkiThresholdStatus,
    measured_uki_blake3: Option<alloc::string::String>,
    kek_commitment_hex: Option<alloc::string::String>,
    reason: alloc::string::String,
    uki_denial: Option<crate::uki_attest::UkiAttestationDenial>,
    threshold_error: Option<crate::threshold::ThresholdError>,
}

fn fail_unseal(
    request: &SiliconToCommitUnsealRequest<'_>,
    observed_k: u8,
    detail: FailureDetail,
) -> SiliconToCommitFailure {
    let receipt = build_receipt(ReceiptBuildInput {
        status: detail.status,
        machine_id: request.machine_id,
        uki_generation_id: request.uki_generation_id,
        measured_uki_blake3: detail.measured_uki_blake3,
        threshold_k: observed_k,
        shares_presented: request.shares.len(),
        kek_commitment_hex: detail.kek_commitment_hex,
        signer_bindings: alloc::vec::Vec::new(),
    });
    SiliconToCommitFailure {
        status: detail.status,
        reason: detail.reason,
        uki_denial: detail.uki_denial,
        threshold_error: detail.threshold_error,
        receipt: alloc::boxed::Box::new(receipt),
    }
}
