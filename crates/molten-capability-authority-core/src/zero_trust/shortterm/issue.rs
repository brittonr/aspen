//! Ephemeral hardware-attested capability lease admission (`<= 15m` / `900s` TTL).

use super::*;

fn validate_lease_request(
    request: &EphemeralLeaseRequest,
    active_revocations: &[alloc::string::String],
) -> core::result::Result<(), EphemeralLeaseError> {
    if request.is_standing_credential {
        return Err(EphemeralLeaseError::StandingCredentialForbidden);
    }
    if request.requested_ttl_secs == 0 {
        return Err(EphemeralLeaseError::ZeroTtlForbidden);
    }
    if request.requested_ttl_secs > crate::zero_trust::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS {
        return Err(EphemeralLeaseError::TtlExceedsFifteenMinuteCeiling {
            requested_secs: request.requested_ttl_secs,
            max_secs: crate::zero_trust::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS,
        });
    }
    if molten_preserves_core::identity::validate_ref(&request.principal_ref).is_err() {
        return Err(EphemeralLeaseError::InvalidContentRef("principal_ref"));
    }
    if molten_preserves_core::identity::validate_ref(&request.holder_ref).is_err() {
        return Err(EphemeralLeaseError::InvalidContentRef("holder_ref"));
    }
    if molten_preserves_core::identity::validate_ref(&request.revocation_ref).is_err() {
        return Err(EphemeralLeaseError::InvalidContentRef("revocation_ref"));
    }
    if request.scope.trim().is_empty() {
        return Err(EphemeralLeaseError::EmptyField("scope"));
    }
    if request.ability.trim().is_empty() {
        return Err(EphemeralLeaseError::EmptyField("ability"));
    }
    if active_revocations.contains(&request.principal_ref)
        || active_revocations.contains(&request.holder_ref)
        || active_revocations.contains(&request.revocation_ref)
    {
        return Err(EphemeralLeaseError::LeaseOrPrincipalRevoked);
    }
    debug_assert!(!request.is_standing_credential);
    debug_assert!(request.requested_ttl_secs <= crate::zero_trust::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS);
    Ok(())
}

fn encode_ephemeral_lease_value(
    request: &EphemeralLeaseRequest,
    expires_at_secs: u64,
    witness: &crate::zero_trust::attestation::VerifiedHardwareAttestationWitness,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("admitted-ephemeral-capability-lease-v1", alloc::vec![
        molten_preserves_core::build::string(EPHEMERAL_LEASE_ADMISSION_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("principal-ref", alloc::vec![molten_preserves_core::build::string(
            &request.principal_ref
        )]),
        molten_preserves_core::build::record("holder-ref", alloc::vec![molten_preserves_core::build::string(
            &request.holder_ref
        )]),
        molten_preserves_core::build::record("revocation-ref", alloc::vec![molten_preserves_core::build::string(
            &request.revocation_ref
        )]),
        molten_preserves_core::build::record("scope", alloc::vec![molten_preserves_core::build::string(
            &request.scope
        )]),
        molten_preserves_core::build::record("ability", alloc::vec![molten_preserves_core::build::string(
            &request.ability
        )]),
        molten_preserves_core::build::record("issued-at-secs", alloc::vec![molten_preserves_core::build::u64_value(
            request.now_secs
        )]),
        molten_preserves_core::build::record("expires-at-secs", alloc::vec![molten_preserves_core::build::u64_value(
            expires_at_secs
        )]),
        molten_preserves_core::build::record("attestation-root", alloc::vec![molten_preserves_core::build::string(
            witness.root_kind().as_str()
        )]),
        molten_preserves_core::build::record("attestation-digest-ref", alloc::vec![
            molten_preserves_core::build::string(witness.attestation_digest_ref())
        ]),
    ])
}

/// Admits an ephemeral Aspen capability lease fail-closed (`<= 900s` TTL, zero standing
/// credentials, non-constructible [`VerifiedHardwareAttestationWitness`] bound to the request
/// digest).
// r[impl molten.authority.ephemeral_hardware_attested_leases]
pub fn admit_ephemeral_lease(
    request: &EphemeralLeaseRequest,
    attestation: Option<&crate::zero_trust::attestation::VerifiedHardwareAttestationWitness>,
    active_revocations: &[alloc::string::String],
) -> core::result::Result<(AdmittedEphemeralLease, EphemeralLeaseAdmissionReceipt), EphemeralLeaseError> {
    validate_lease_request(request, active_revocations)?;

    let Some(witness) = attestation else {
        return Err(EphemeralLeaseError::MissingHardwareAttestationWitness);
    };
    let expected_digest = request.canonical_digest_ref();
    if !witness.matches_request_digest(&expected_digest) {
        return Err(EphemeralLeaseError::AttestationDigestMismatch);
    }
    if !witness.is_fresh_at(request.now_secs) {
        return Err(EphemeralLeaseError::AttestationStaleOrFuture);
    }

    let expires_at_secs = request
        .now_secs
        .checked_add(request.requested_ttl_secs)
        .ok_or(EphemeralLeaseError::ExpiryTimestampOverflow)?;

    let lease_value = encode_ephemeral_lease_value(request, expires_at_secs, witness);
    let lease_ref = molten_preserves_core::build::canonical_hash(&lease_value);
    debug_assert!(expires_at_secs > request.now_secs);
    debug_assert!(!lease_ref.is_empty());

    let lease = AdmittedEphemeralLease {
        lease_ref: lease_ref.clone(),
        principal_ref: request.principal_ref.clone(),
        holder_ref: request.holder_ref.clone(),
        revocation_ref: request.revocation_ref.clone(),
        scope: request.scope.clone(),
        ability: request.ability.clone(),
        issued_at_secs: request.now_secs,
        expires_at_secs,
        attestation_root: witness.root_kind(),
        attestation_digest_ref: alloc::string::String::from(witness.attestation_digest_ref()),
    };
    let receipt = EphemeralLeaseAdmissionReceipt {
        schema: alloc::string::String::from(EPHEMERAL_LEASE_ADMISSION_RECEIPT_SCHEMA),
        lease_ref: lease_ref.clone(),
        principal_ref: request.principal_ref.clone(),
        holder_ref: request.holder_ref.clone(),
        revocation_ref: request.revocation_ref.clone(),
        ttl_secs: request.requested_ttl_secs,
        expires_at_secs,
        attestation_root: witness.root_kind(),
        attestation_digest_ref: alloc::string::String::from(witness.attestation_digest_ref()),
        value: lease_value,
        receipt_ref: lease_ref,
    };
    Ok((lease, receipt))
}
