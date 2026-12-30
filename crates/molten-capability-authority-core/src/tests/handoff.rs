//! Positive & planted-negative unit tests for Continuity `t8` biometric/hardware-key UCAN lease
//! admission and strict non-escalating attenuation (`onix.mesh.lease.v1`).

use crate::continuity_lease::*;
use crate::zero_trust::attestation::HardwareAttestationVerifierPort;

fn b3(ch: char) -> String {
    format!("blake3:{}", core::iter::repeat_n(ch, 64).collect::<String>())
}

struct TestBiometricOracle {
    raw_biometric_secret: Vec<u8>,
}

impl TestBiometricOracle {
    fn sign_request(&self, digest: &str) -> Vec<u8> {
        let mut out = self.raw_biometric_secret.clone();
        out.extend_from_slice(digest.as_bytes());
        out
    }

    fn attest(
        &self,
        request: &LeaseRequestAssertion,
        now_secs: u64,
    ) -> crate::zero_trust::attestation::VerifiedHardwareAttestationWitness {
        let digest = request.canonical_digest_ref();
        let ev = crate::zero_trust::attestation::UntrustedHardwareAttestationEvidence {
            root_kind: crate::zero_trust::attestation::HardwareAttestationRootKind::IphoneSecureEnclaveFaceId,
            cohort_ref: "personal-mesh".to_string(),
            request_digest_ref: digest.clone(),
            attestation_payload_bytes: self.sign_request(&digest),
            attested_at_secs: now_secs - 2,
        };
        crate::zero_trust::attestation::verify_hardware_attestation_evidence(self, &ev, &digest, now_secs)
            .expect("valid biometric attestation")
    }
}

impl HardwareAttestationVerifierPort for TestBiometricOracle {
    fn is_hardware_backed(&self) -> bool {
        true
    }

    fn verify_hardware_attestation(
        &self,
        evidence: &crate::zero_trust::attestation::UntrustedHardwareAttestationEvidence,
        expected_request_digest_ref: &str,
    ) -> Result<(), crate::zero_trust::attestation::HardwareAttestationError> {
        if evidence.attestation_payload_bytes == self.sign_request(expected_request_digest_ref) {
            Ok(())
        } else {
            Err(crate::zero_trust::attestation::HardwareAttestationError::CryptographicVerificationFailed(
                "biometric assertion mismatch".to_string(),
            ))
        }
    }
}

fn sample_parent(now_secs: u64) -> ParentContinuityDelegation {
    ParentContinuityDelegation {
        delegation_ref: b3('1'),
        issuer_ref: b3('2'),
        allowed_ports: vec![
            molten_core::fabric::MESH_DROP_PORT_ID.to_string(),
            molten_core::fabric::MESH_LENS_PORT_ID.to_string(),
        ],
        namespace_prefix: "continuity.personal.alice".to_string(),
        allowed_operation_classes: vec!["read".to_string(), "transfer".to_string(), "query".to_string()],
        max_bytes: 16_777_216,
        max_items: 256,
        expires_at_secs: now_secs + 1_200,
        revocation_chain_refs: vec![b3('3')],
        required_caveats: vec!["require-hardware-attestation".to_string()],
    }
}

fn sample_request(now_secs: u64) -> LeaseRequestAssertion {
    LeaseRequestAssertion {
        schema: molten_core::fabric::MESH_LEASE_REQUEST_SCHEMA_REF.to_string(),
        lease_port_id: molten_core::fabric::MESH_LEASE_PORT_ID.to_string(),
        parent_delegation_ref: b3('1'),
        holder_ref: b3('4'),
        revocation_ref: b3('5'),
        target_ports: vec![molten_core::fabric::MESH_DROP_PORT_ID.to_string()],
        namespace_scope: "continuity.personal.alice.drop".to_string(),
        operation_classes: vec!["transfer".to_string()],
        max_bytes: 4_194_304,
        max_items: 32,
        expires_at_secs: now_secs + 600,
        caveats: vec![
            "require-hardware-attestation".to_string(),
            "require-biometric-presence".to_string(),
        ],
        is_ambient_transport_identity_claim: false,
    }
}

// r[verify molten.authority.biometric_ucan_lease_binding]
// r[verify molten.authority.midstream_observe_revocation]
#[test]
fn biometric_ucan_admits_attenuates_excludes_biometric_material_and_blocks_revoked_reconnect() {
    let now_secs = 1_700_000_000;
    let secret_marker = b"RAW-BIOMETRIC-PRIVATE-KEY-SENTINEL-DO-NOT-LEAK";
    let oracle = TestBiometricOracle {
        raw_biometric_secret: secret_marker.to_vec(),
    };
    let parent = sample_parent(now_secs);
    let req = sample_request(now_secs);
    let witness = oracle.attest(&req, now_secs);

    // 1. Admit biometric lease and confirm zero private/biometric bytes leak into canonical receipt.
    let admitted = admit_biometric_continuity_lease(&parent, &req, Some(&witness), &[], now_secs)
        .expect("valid biometric lease admits");
    assert_eq!(admitted.receipt.decision, "pass");
    assert_eq!(admitted.delegation.target_ports, vec![molten_core::fabric::MESH_DROP_PORT_ID.to_string()]);
    assert_eq!(admitted.delegation.expires_at_secs, now_secs + 600);
    let encoded_receipt = molten_preserves_core::writer::encode_canonical(&admitted.receipt.value);
    assert!(
        !encoded_receipt.windows(secret_marker.len()).any(|w| w == secret_marker),
        "canonical admission receipt MUST NOT expose raw biometric or private key bytes"
    );

    // 2. Strictly narrower child attenuation succeeds.
    let child_req = LeaseRequestAssertion {
        schema: molten_core::fabric::MESH_LEASE_REQUEST_SCHEMA_REF.to_string(),
        lease_port_id: molten_core::fabric::MESH_LEASE_PORT_ID.to_string(),
        parent_delegation_ref: admitted.delegation.lease_ref.clone(),
        holder_ref: b3('6'),
        revocation_ref: b3('7'),
        target_ports: vec![molten_core::fabric::MESH_DROP_PORT_ID.to_string()],
        namespace_scope: "continuity.personal.alice.drop.session1".to_string(),
        operation_classes: vec!["transfer".to_string()],
        max_bytes: 1_048_576,
        max_items: 8,
        expires_at_secs: now_secs + 300,
        caveats: vec![
            "require-hardware-attestation".to_string(),
            "require-biometric-presence".to_string(),
            "single-session-only".to_string(),
        ],
        is_ambient_transport_identity_claim: false,
    };
    let child_witness = oracle.attest(&child_req, now_secs);
    let child = attenuate_continuity_lease(&admitted.delegation, &child_req, Some(&child_witness), &[], now_secs)
        .expect("narrower child attenuation succeeds");
    assert_eq!(child.delegation.max_bytes, 1_048_576);
    assert!(child.delegation.revocation_chain_refs.contains(&b3('5')));
    assert!(child.delegation.revocation_chain_refs.contains(&b3('7')));

    // 3. Revoking parent lease's revocation_ref immediately denies child reconnect BEFORE expiry!
    verify_presented_continuity_lease(&child.delegation, &[], now_secs + 60).expect("unrevoked lease valid");
    let revoked_err = verify_presented_continuity_lease(&child.delegation, &[b3('5')], now_secs + 60)
        .expect_err("revoked parent lease must deny child reconnect before expiry");
    assert_eq!(revoked_err.kind, ContinuityLeaseDenialKind::LeaseOrDelegationRevoked(b3('5')));
    assert_eq!(revoked_err.decision, "deny");
}

fn assert_caveat_ambient_and_attestation_denials(
    parent: &ParentContinuityDelegation,
    oracle: &TestBiometricOracle,
    now_secs: u64,
) {
    // 4. Unknown caveat MUST deny fail-closed!
    let mut unknown_caveat = sample_request(now_secs);
    unknown_caveat.caveats.push("unrecognized-future-caveat".to_string());
    let w4 = oracle.attest(&unknown_caveat, now_secs);
    let err = admit_biometric_continuity_lease(parent, &unknown_caveat, Some(&w4), &[], now_secs)
        .expect_err("unknown caveat must deny");
    assert_eq!(err.kind, ContinuityLeaseDenialKind::UnknownCaveat("unrecognized-future-caveat".to_string()));

    // 5. Dropping parent's required caveat MUST deny fail-closed!
    let mut dropped_caveat = sample_request(now_secs);
    dropped_caveat.caveats = vec!["require-biometric-presence".to_string()];
    let w5 = oracle.attest(&dropped_caveat, now_secs);
    let err = admit_biometric_continuity_lease(parent, &dropped_caveat, Some(&w5), &[], now_secs)
        .expect_err("dropping parent caveat must deny");
    assert_eq!(
        err.kind,
        ContinuityLeaseDenialKind::CaveatDroppedEscalation("require-hardware-attestation".to_string())
    );

    // 6. Ambient transport-identity claim MUST deny fail-closed!
    let mut ambient = sample_request(now_secs);
    ambient.is_ambient_transport_identity_claim = true;
    let w6 = oracle.attest(&ambient, now_secs);
    let err = admit_biometric_continuity_lease(parent, &ambient, Some(&w6), &[], now_secs)
        .expect_err("ambient transport claim must deny");
    assert_eq!(err.kind, ContinuityLeaseDenialKind::AmbientTransportIdentityForbidden);

    // 7. Missing/invalid revocation ref MUST deny fail-closed!
    let mut missing_rev = sample_request(now_secs);
    missing_rev.revocation_ref = String::new();
    let err = admit_biometric_continuity_lease(parent, &missing_rev, Some(&w6), &[], now_secs)
        .expect_err("missing revocation ref must deny");
    assert_eq!(err.kind, ContinuityLeaseDenialKind::MissingOrInvalidRevocationRef);

    // 8. Missing hardware attestation witness (`None`) or unwired verifier MUST deny fail-closed!
    let valid_req = sample_request(now_secs);
    let err = admit_biometric_continuity_lease(parent, &valid_req, None, &[], now_secs)
        .expect_err("missing attestation witness must deny");
    assert_eq!(err.kind, ContinuityLeaseDenialKind::MissingHardwareAttestationWitness);

    let unwired_ev = crate::zero_trust::attestation::UntrustedHardwareAttestationEvidence {
        root_kind: crate::zero_trust::attestation::HardwareAttestationRootKind::IphoneSecureEnclaveFaceId,
        cohort_ref: "personal-mesh".to_string(),
        request_digest_ref: valid_req.canonical_digest_ref(),
        attestation_payload_bytes: vec![0x01; 32],
        attested_at_secs: now_secs - 1,
    };
    assert_eq!(
        crate::zero_trust::attestation::verify_hardware_attestation_evidence(
            &crate::zero_trust::attestation::UnwiredHardwareAttestationVerifier,
            &unwired_ev,
            &valid_req.canonical_digest_ref(),
            now_secs
        ),
        Err(crate::zero_trust::attestation::HardwareAttestationError::UnwiredHardwareVerifier)
    );
}

// r[verify molten.authority.biometric_ucan_lease_binding]
#[test]
fn escalating_attenuation_unknown_caveat_over_900s_ttl_or_missing_attestation_denies_fail_closed() {
    let now_secs = 1_700_000_000;
    let oracle = TestBiometricOracle {
        raw_biometric_secret: b"test-secret".to_vec(),
    };
    let mut parent = sample_parent(now_secs);
    parent.allowed_ports = vec![molten_core::fabric::MESH_LENS_PORT_ID.to_string()];

    // 1. Widening port scope from `onix.mesh.lens.v1` to `onix.mesh.drop.v1` MUST deny!
    let widen_port = sample_request(now_secs);
    let w1 = oracle.attest(&widen_port, now_secs);
    let err = admit_biometric_continuity_lease(&parent, &widen_port, Some(&w1), &[], now_secs)
        .expect_err("port escalation must deny");
    assert_eq!(
        err.kind,
        ContinuityLeaseDenialKind::PortScopeEscalation(molten_core::fabric::MESH_DROP_PORT_ID.to_string())
    );
    assert_eq!(err.decision, "deny");

    parent.allowed_ports = vec![
        molten_core::fabric::MESH_DROP_PORT_ID.to_string(),
        molten_core::fabric::MESH_LENS_PORT_ID.to_string(),
    ];

    // 2. Extending expiry beyond parent delegation MUST deny!
    let mut extend_exp = sample_request(now_secs);
    extend_exp.expires_at_secs = parent.expires_at_secs + 1;
    let w2 = oracle.attest(&extend_exp, now_secs);
    let err = admit_biometric_continuity_lease(&parent, &extend_exp, Some(&w2), &[], now_secs)
        .expect_err("expiry escalation must deny");
    assert_eq!(err.kind, ContinuityLeaseDenialKind::ExpiryEscalation {
        requested_expires: parent.expires_at_secs + 1,
        parent_expires: parent.expires_at_secs,
    });

    // 3. TTL > 900s (even when parent expires later) MUST deny!
    let mut over_ttl = sample_request(now_secs);
    over_ttl.expires_at_secs = now_secs + 901;
    let w3 = oracle.attest(&over_ttl, now_secs);
    let err = admit_biometric_continuity_lease(&parent, &over_ttl, Some(&w3), &[], now_secs)
        .expect_err("TTL > 900s must deny");
    assert_eq!(err.kind, ContinuityLeaseDenialKind::TtlExceedsCeiling {
        requested_secs: 901,
        max_secs: 900,
    });

    assert_caveat_ambient_and_attestation_denials(&parent, &oracle, now_secs);
}
