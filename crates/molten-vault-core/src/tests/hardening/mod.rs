//! Unit tests for `2-of-4` hardware/physical threshold root custody, ephemeral hardware-attested
//! leases (`<= 15m`), and zero-network / zero-Raft Break-Glass Local Recovery.

mod custody;
mod drill;

use crate::FrostSignatureVerifierPort;
use crate::HardwareAssertionVerifierPort;
use crate::HardwareAttestationVerifierPort;
use crate::RecoveryCapabilityKeyPort;

pub(super) const ACTION_DIGEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const GROUP_COMMITMENT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub(super) const PROOF_HEX: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
pub(super) const AGG_SIG_HEX: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

pub(super) struct TestHardwareAttestationOracle {
    pub(super) is_hardware_backed: bool,
    pub(super) device_secret: [u8; 32],
}

impl TestHardwareAttestationOracle {
    pub(super) fn sign_payload(
        &self,
        root_kind: crate::HardwareAttestationRootKind,
        request_digest: &str,
    ) -> alloc::vec::Vec<u8> {
        let mut h = blake3::Hasher::new_keyed(&self.device_secret);
        h.update(b"test-only-hw-attest-oracle\0");
        h.update(root_kind.as_str().as_bytes());
        h.update(request_digest.as_bytes());
        h.finalize().as_bytes().to_vec()
    }
}

impl HardwareAttestationVerifierPort for TestHardwareAttestationOracle {
    fn is_hardware_backed_verifier(&self) -> bool {
        self.is_hardware_backed
    }

    fn verify_hardware_evidence(
        &self,
        evidence: &crate::HardwareAttestationEvidence,
        expected_request_digest_hex: &str,
    ) -> core::result::Result<(), crate::SecretError> {
        let expected = self.sign_payload(evidence.root_kind, expected_request_digest_hex);
        if evidence.attestation_payload_bytes == expected {
            Ok(())
        } else {
            Err(crate::SecretError::Unauthorized(alloc::string::String::from(
                "hardware attestation cryptographic verification failed",
            )))
        }
    }
}

pub(super) struct TestFrostVerifier {
    pub(super) accept: bool,
}

impl FrostSignatureVerifierPort for TestFrostVerifier {
    fn verify_and_aggregate(
        &self,
        _ctx: crate::FrostSigningContext<'_>,
        submissions: &[crate::FrostPartialSignatureSubmission],
    ) -> core::result::Result<alloc::string::String, crate::SecretError> {
        if !self.accept || submissions.len() < 2 {
            return Err(crate::SecretError::Unauthorized(alloc::string::String::from(
                "FROST signature verification failed",
            )));
        }
        Ok(alloc::string::String::from(AGG_SIG_HEX))
    }
}

pub(super) struct ConsoleChallengeSpec<'a> {
    pub(super) node_id: &'a str,
    pub(super) generation: u64,
    pub(super) key_id: &'a str,
    pub(super) tty: &'a str,
    pub(super) nonce: &'a [u8; 32],
}

pub(super) struct TestHardwareConsoleOracle {
    pub(super) is_asymmetric: bool,
    pub(super) device_private_key: [u8; 32],
}

impl TestHardwareConsoleOracle {
    pub(super) fn public_key(&self) -> [u8; 32] {
        blake3::derive_key("test-only-yubikey-public-key", &self.device_private_key)
    }

    pub(super) fn sign_challenge(&self, spec: ConsoleChallengeSpec<'_>) -> alloc::vec::Vec<u8> {
        let mut h = blake3::Hasher::new_keyed(&self.device_private_key);
        h.update(b"test-only-yubikey-assertion\0");
        h.update(spec.node_id.as_bytes());
        h.update(&spec.generation.to_le_bytes());
        h.update(spec.key_id.as_bytes());
        h.update(spec.tty.as_bytes());
        h.update(spec.nonce);
        h.finalize().as_bytes().to_vec()
    }
}

impl HardwareAssertionVerifierPort for TestHardwareConsoleOracle {
    fn is_asymmetric_hardware_verifier(&self) -> bool {
        self.is_asymmetric
    }

    fn verify_hardware_assertion(
        &self,
        input: &crate::HardwareConsoleAssertionInput<'_>,
    ) -> core::result::Result<(), crate::SecretError> {
        if !crate::identity::encoding::ct_eq_bytes(input.public_key_bytes, &self.public_key()) {
            return Err(crate::SecretError::Unauthorized(alloc::string::String::from("hardware public key mismatch")));
        }
        let expected = self.sign_challenge(ConsoleChallengeSpec {
            node_id: input.node_id,
            generation: input.generation,
            key_id: input.key_id,
            tty: input.local_console_tty,
            nonce: input.challenge_nonce,
        });
        if input.signature_bytes == expected.as_slice() {
            Ok(())
        } else {
            Err(crate::SecretError::Unauthorized(alloc::string::String::from(
                "asymmetric hardware console assertion verification failed",
            )))
        }
    }
}

pub(super) struct TestTpmSealedKeyPort(pub(super) [u8; 32]);

impl RecoveryCapabilityKeyPort for TestTpmSealedKeyPort {
    fn unseal_local_recovery_signing_key(
        &self,
        _node_id: &str,
        _generation: u64,
    ) -> core::result::Result<crate::CapabilityAuthorityKey, crate::SecretError> {
        Ok(crate::CapabilityAuthorityKey::from_bytes(self.0))
    }
}

pub(super) fn signed_hw_attestation(
    oracle: &TestHardwareAttestationOracle,
    root_kind: crate::HardwareAttestationRootKind,
    now_ms: u64,
) -> crate::HardwareAttestationEvidence {
    crate::HardwareAttestationEvidence {
        root_kind,
        cohort_ref: alloc::string::String::from("prod-cohort-1"),
        request_digest_blake3: alloc::string::String::from(ACTION_DIGEST),
        attestation_payload_bytes: oracle.sign_payload(root_kind, ACTION_DIGEST),
        attested_at_ms: now_ms.saturating_sub(5_000),
    }
}

pub(super) fn sample_recovery_anchor(
    kek: &crate::ClusterKek,
    public_key: &[u8; 32],
) -> crate::SealedLocalRecoveryAnchor {
    let commitment_hex = crate::identity::encoding::encode_lower_hex(&crate::compute_kek_commitment(kek.as_bytes()));
    crate::SealedLocalRecoveryAnchor {
        schema: alloc::string::String::from(crate::SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA),
        node_id: alloc::string::String::from("node-01"),
        generation: 5,
        kek_commitment_blake3: commitment_hex,
        admitted_hardware_keys: alloc::vec![crate::AdmittedHardwareRecoveryKey {
            key_id: alloc::string::String::from("yubikey-console"),
            root_kind: crate::HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv,
            public_key_hex: crate::identity::encoding::encode_lower_hex(public_key),
        }],
    }
}

pub(super) fn nonce_for_index(idx: u64) -> [u8; 32] {
    let mut entropy = [0u8; 32];
    entropy[..8].copy_from_slice(&idx.to_le_bytes());
    entropy[31] = 0xA5;
    entropy
}
