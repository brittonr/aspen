//! Positive & planted-negative unit tests for Wave 2 Zero-Trust pure-core authority (`t1`, `t3`,
//! `t6`, `t8`, `t9`, `t10`). Every negative assertion checks an exact typed error variant.

mod case1;
mod case10;
mod case3;
mod case68;
mod case9;

use alloc::string::ToString;

use super::*;

pub(super) fn b3(ch: char) -> alloc::string::String {
    let hex: alloc::string::String = core::iter::repeat_n(ch, 64).collect();
    alloc::format!("blake3:{hex}")
}

/// Test-only asymmetric hardware attestation oracle (private key distinct from evidence payload).
pub(super) struct TestHwAttestationOracle {
    pub is_hardware_backed: bool,
    pub secret_tag: [u8; 4],
}

#[derive(Clone, Copy)]
pub(super) struct AttestationClock {
    pub(super) attested_at_secs: u64,
    pub(super) now_secs: u64,
}

impl TestHwAttestationOracle {
    pub(super) fn sign(&self, root: HardwareAttestationRootKind, digest: &str) -> alloc::vec::Vec<u8> {
        let mut out = self.secret_tag.to_vec();
        out.extend_from_slice(root.as_str().as_bytes());
        out.extend_from_slice(digest.as_bytes());
        out
    }

    pub(super) fn mint(
        &self,
        root: HardwareAttestationRootKind,
        digest: &str,
        clock: AttestationClock,
    ) -> VerifiedHardwareAttestationWitness {
        let ev = UntrustedHardwareAttestationEvidence {
            root_kind: root,
            cohort_ref: "prod-cohort-1".to_string(),
            request_digest_ref: digest.to_string(),
            attestation_payload_bytes: self.sign(root, digest),
            attested_at_secs: clock.attested_at_secs,
        };
        verify_hardware_attestation_evidence(self, &ev, digest, clock.now_secs).expect("valid oracle attestation mints")
    }
}

impl HardwareAttestationVerifierPort for TestHwAttestationOracle {
    fn is_hardware_backed(&self) -> bool {
        self.is_hardware_backed
    }

    fn verify_hardware_attestation(
        &self,
        evidence: &UntrustedHardwareAttestationEvidence,
        expected_request_digest_ref: &str,
    ) -> core::result::Result<(), HardwareAttestationError> {
        if evidence.attestation_payload_bytes == self.sign(evidence.root_kind, expected_request_digest_ref) {
            Ok(())
        } else {
            Err(HardwareAttestationError::CryptographicVerificationFailed("signature mismatch".to_string()))
        }
    }
}

pub(super) struct TestThresholdVerifier;

impl ThresholdApprovalVerifierPort for TestThresholdVerifier {
    fn is_threshold_verifier_wired(&self) -> bool {
        true
    }

    fn verify_threshold_quorum(
        &self,
        _claim: &ThresholdRootApprovalClaim,
        _now_secs: u64,
    ) -> core::result::Result<(), ThresholdWitnessError> {
        Ok(())
    }
}

pub(super) struct TestBreakGlassVerifier;

impl BreakGlassDrillVerifierPort for TestBreakGlassVerifier {
    fn is_break_glass_verifier_wired(&self) -> bool {
        true
    }

    fn verify_break_glass_drill(
        &self,
        _claim: &BreakGlassDrillReceiptClaim,
        _now_secs: u64,
    ) -> core::result::Result<(), ThresholdWitnessError> {
        Ok(())
    }
}

pub(super) struct TestLeanKernelPort {
    pub elapsed_us: u64,
    pub drop_theorem: Option<&'static str>,
}

impl NoStdLeanKernelReplayPort for TestLeanKernelPort {
    fn is_verified_lean_435_kernel(&self) -> bool {
        true
    }

    fn replay_nld1_proof(
        &self,
        bundle: &DecisionGateNpkgV3Bundle,
        _expected_lean_kernel_digest_ref: &str,
    ) -> core::result::Result<Nld1ReplayVerification, NpkgGateError> {
        let mut verified_theorems = bundle.proved_theorems.clone();
        if let Some(drop) = self.drop_theorem {
            verified_theorems.retain(|t| t != drop);
        }
        Ok(Nld1ReplayVerification {
            verified_proof_digest_ref: compute_nld1_proof_digest_ref(&bundle.proof_bytes),
            verified_theorems,
            replay_elapsed_us: self.elapsed_us,
        })
    }
}

pub(super) struct MatchingLoweredEvaluator;

impl LoweredDecisionGatePort for MatchingLoweredEvaluator {
    fn evaluate_probe(&self, probe: DecisionGateProbe) -> DecisionGateOutcome {
        evaluate_rust_decision_gate_probe(probe)
    }
}

pub(super) struct DivergentLoweredEvaluator;

impl LoweredDecisionGatePort for DivergentLoweredEvaluator {
    fn evaluate_probe(&self, probe: DecisionGateProbe) -> DecisionGateOutcome {
        match probe {
            DecisionGateProbe::EphemeralLease { ttl_secs: 901, .. } => DecisionGateOutcome::Admit,
            other => evaluate_rust_decision_gate_probe(other),
        }
    }
}

pub(super) struct SampleGrantSpec<'a> {
    pub(super) ability: &'a str,
    pub(super) holder_ref: &'a str,
    pub(super) policy_ref: &'a str,
    pub(super) at_tick: u64,
}

pub(super) fn sample_grant_pair(
    spec: SampleGrantSpec<'_>,
) -> (crate::credential::tokens::GrantProofset, crate::credential::tokens::GrantRequest) {
    let SampleGrantSpec {
        ability,
        holder_ref,
        policy_ref,
        at_tick,
    } = spec;
    let token = crate::credential::tokens::GrantToken {
        token_kind: "authority-token".to_string(),
        issuer_ref: b3('1'),
        holder_ref: holder_ref.to_string(),
        session_ref: b3('2'),
        context_ref: b3('3'),
        resource_ref: b3('4'),
        ability: ability.to_string(),
        scope: "local-host".to_string(),
        attenuation: "attenuated".to_string(),
        caveats: alloc::vec!["hw-attested".to_string()],
        expires_at_tick: at_tick + 500,
        revoked_refs: alloc::vec::Vec::new(),
        policy_refs: alloc::vec![policy_ref.to_string()],
        resource_refs: alloc::vec![b3('4')],
        delegation_refs: alloc::vec![b3('5')],
        evidence_refs: alloc::vec![b3('6')],
    };
    let proofset = crate::credential::tokens::GrantProofset {
        holder_ref: holder_ref.to_string(),
        session_ref: b3('2'),
        context_ref: b3('3'),
        tokens: alloc::vec![token],
        policy_refs: alloc::vec![policy_ref.to_string()],
        resource_refs: alloc::vec![b3('4')],
        revocation_refs: alloc::vec::Vec::new(),
        evidence_refs: alloc::vec![b3('6')],
    };
    let req = crate::credential::tokens::GrantRequest {
        holder_ref: holder_ref.to_string(),
        session_ref: b3('2'),
        context_ref: b3('3'),
        resource_ref: b3('4'),
        ability: ability.to_string(),
        scope: "local-host".to_string(),
        at_tick,
        required_policy_refs: alloc::vec![policy_ref.to_string()],
        required_resource_refs: alloc::vec![b3('4')],
        required_token_kind: Some("authority-token".to_string()),
        caveat_context: alloc::vec!["hw-attested".to_string()],
    };
    assert_eq!(proofset.holder_ref, req.holder_ref);
    assert_eq!(proofset.tokens.len(), 1);
    (proofset, req)
}
