//! Zero-Trust `t3` ephemeral hardware-attested capability lease tests.

use alloc::string::ToString;

use super::*;

// r[verify molten.authority.ephemeral_hardware_attested_leases]
#[test]
fn t3_ephemeral_capability_lease_enforces_900s_ttl_non_constructible_attestation_and_denies_standing() {
    let now_secs = 1_700_000_000;
    let oracle = TestHwAttestationOracle {
        is_hardware_backed: true,
        secret_tag: [0xA1, 0xB2, 0xC3, 0xD4],
    };
    let req = EphemeralCapabilityLeaseRequest {
        principal_ref: b3('1'),
        holder_ref: b3('2'),
        revocation_ref: b3('3'),
        scope: "fabric.mesh".to_string(),
        ability: "mesh-stream".to_string(),
        requested_ttl_secs: MAX_EPHEMERAL_LEASE_TTL_SECS,
        is_standing_credential: false,
        now_secs,
    };
    let digest = req.canonical_digest_ref();

    // Negative 1: Unwired hardware attestation verifier MUST deny fail-closed!
    let ev = UntrustedHardwareAttestationEvidence {
        root_kind: HardwareAttestationRootKind::IphoneSecureEnclaveFaceId,
        cohort_ref: "prod-cohort-1".to_string(),
        request_digest_ref: digest.clone(),
        attestation_payload_bytes: oracle.sign(HardwareAttestationRootKind::IphoneSecureEnclaveFaceId, &digest),
        attested_at_secs: now_secs - 5,
    };
    assert_eq!(
        verify_hardware_attestation_evidence(&UnwiredHardwareAttestationVerifier, &ev, &digest, now_secs),
        Err(HardwareAttestationError::UnwiredHardwareVerifier)
    );

    // Positive: Valid verified hardware attestation witness admits <= 900s lease.
    let witness = oracle.mint(HardwareAttestationRootKind::IphoneSecureEnclaveFaceId, &digest, now_secs - 5, now_secs);
    let (lease, receipt) = admit_ephemeral_capability_lease(&req, Some(&witness), &[]).expect("valid lease admits");
    assert_eq!(lease.expires_at_secs(), now_secs + 900);
    assert_eq!(receipt.ttl_secs, 900);

    // Negative 2: Standing credential MUST deny fail-closed.
    let mut standing = req.clone();
    standing.is_standing_credential = true;
    assert_eq!(
        admit_ephemeral_capability_lease(&standing, Some(&witness), &[]),
        Err(EphemeralLeaseError::StandingCredentialForbidden)
    );

    // Negative 3: TTL > 900s (901s) MUST deny fail-closed.
    let mut over_ttl = req.clone();
    over_ttl.requested_ttl_secs = 901;
    assert_eq!(
        admit_ephemeral_capability_lease(&over_ttl, Some(&witness), &[]),
        Err(EphemeralLeaseError::TtlExceedsFifteenMinuteCeiling {
            requested_secs: 901,
            max_secs: 900,
        })
    );

    // Negative 4: Missing attestation witness (`None`) MUST deny fail-closed.
    assert_eq!(
        admit_ephemeral_capability_lease(&req, None, &[]),
        Err(EphemeralLeaseError::MissingHardwareAttestationWitness)
    );

    // Negative 5: Revoked principal/lease denies fail-closed.
    assert_eq!(
        admit_ephemeral_capability_lease(&req, Some(&witness), &[b3('3')]),
        Err(EphemeralLeaseError::LeaseOrPrincipalRevoked)
    );
}
