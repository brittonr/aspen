//! Positive & planted-negative unit tests for Wave 2 Zero-Trust pure-core authority (`t1`, `t3`,
//! `t6`, `t8`, `t9`, `t10`). Every negative assertion checks an exact typed error variant.

use alloc::string::ToString;

use super::*;

fn b3(ch: char) -> alloc::string::String {
    let hex: alloc::string::String = core::iter::repeat_n(ch, 64).collect();
    alloc::format!("blake3:{hex}")
}

/// Test-only asymmetric hardware attestation oracle (private key distinct from evidence payload).
struct TestHwAttestationOracle {
    is_hardware_backed: bool,
    secret_tag: [u8; 4],
}

impl TestHwAttestationOracle {
    fn sign(&self, root: HardwareAttestationRootKind, digest: &str) -> alloc::vec::Vec<u8> {
        let mut out = self.secret_tag.to_vec();
        out.extend_from_slice(root.as_str().as_bytes());
        out.extend_from_slice(digest.as_bytes());
        out
    }

    fn mint(
        &self,
        root: HardwareAttestationRootKind,
        digest: &str,
        attested_at_secs: u64,
        now_secs: u64,
    ) -> VerifiedHardwareAttestationWitness {
        let ev = UntrustedHardwareAttestationEvidence {
            root_kind: root,
            cohort_ref: "prod-cohort-1".to_string(),
            request_digest_ref: digest.to_string(),
            attestation_payload_bytes: self.sign(root, digest),
            attested_at_secs,
        };
        verify_hardware_attestation_evidence(self, &ev, digest, now_secs).expect("valid oracle attestation mints")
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

struct TestThresholdVerifier;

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

struct TestBreakGlassVerifier;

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

struct TestLeanKernelPort {
    elapsed_us: u64,
    drop_theorem: Option<&'static str>,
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

struct MatchingLoweredEvaluator;

impl LoweredDecisionGatePort for MatchingLoweredEvaluator {
    fn evaluate_probe(&self, probe: DecisionGateProbe) -> DecisionGateOutcome {
        evaluate_rust_decision_gate_probe(probe)
    }
}

struct DivergentLoweredEvaluator;

impl LoweredDecisionGatePort for DivergentLoweredEvaluator {
    fn evaluate_probe(&self, probe: DecisionGateProbe) -> DecisionGateOutcome {
        match probe {
            DecisionGateProbe::EphemeralLease { ttl_secs: 901, .. } => DecisionGateOutcome::Admit,
            other => evaluate_rust_decision_gate_probe(other),
        }
    }
}

fn sample_capability_pair(
    ability: &str,
    holder_ref: &str,
    policy_ref: &str,
    at_tick: u64,
) -> (crate::credential::tokens::CapabilityProofset, crate::credential::tokens::CapabilityRequest) {
    let token = crate::credential::tokens::CapabilityToken {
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
    let proofset = crate::credential::tokens::CapabilityProofset {
        holder_ref: holder_ref.to_string(),
        session_ref: b3('2'),
        context_ref: b3('3'),
        tokens: alloc::vec![token],
        policy_refs: alloc::vec![policy_ref.to_string()],
        resource_refs: alloc::vec![b3('4')],
        revocation_refs: alloc::vec::Vec::new(),
        evidence_refs: alloc::vec![b3('6')],
    };
    let req = crate::credential::tokens::CapabilityRequest {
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
    (proofset, req)
}

// r[verify molten.fabric_transport.local_unix_peercred_transport]
#[test]
fn t1_local_unix_peercred_binds_provenance_to_capability_and_forbids_ambient_os_identity() {
    let holder_ref = b3('a');
    let policy_ref = b3('b');
    let (proofset, cap_req) = sample_capability_pair("fabric-control", &holder_ref, &policy_ref, 100);
    let proofset_ref = molten_preserves_core::build::canonical_hash(
        &crate::credential::tokens::capability_proofset_value(&proofset).expect("encode proofset"),
    );

    let policy = LocalPeerAuthorityPolicy {
        transport_policy: molten_core::fabric_transport::local_unix_peercred::LocalPeerAdmissionPolicy {
            profile_id: molten_core::fabric_transport::local_unix_peercred::LOCAL_UNIX_PEERCRED_PROFILE.to_string(),
            allowed_uids: alloc::vec![1000],
            allowed_cgroup_prefixes: alloc::vec!["system.slice/aspen-agent.service".to_string()],
            allowed_units: alloc::vec!["aspen-agent.service".to_string()],
            expected_socket_generation: 7,
            requires_pidfd_verification: true,
            enforcement_mode:
                molten_core::fabric_transport::local_unix_peercred::LocalTransportEnforcementMode::Enforce,
        },
        holder_bindings: alloc::vec![LocalPeerHolderBinding {
            uid: 1000,
            required_gid: Some(1000),
            systemd_unit_ref: "aspen-agent.service".to_string(),
            holder_ref: holder_ref.clone(),
            allowed_ports: alloc::vec!["molten.fabric.control.v1".to_string()],
        }],
        required_policy_refs: alloc::vec![policy_ref],
    };
    let obs = molten_core::fabric_transport::local_unix_peercred::LocalPeerCredentialObservation {
        schema: molten_core::fabric_transport::local_unix_peercred::LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA.to_string(),
        uid: 1000,
        gid: 1000,
        pid: 4242,
        cgroup_class_ref: "system.slice/aspen-agent.service".to_string(),
        systemd_unit_ref: "aspen-agent.service".to_string(),
        socket_generation: 7,
        auth_mechanism: molten_core::fabric_transport::local_unix_peercred::LocalPeerAuthMechanism::SoPeerCredAndPidfd,
        is_pidfd_verified: true,
    };
    let binding = molten_core::fabric_transport::local_unix_peercred::LocalPeerCapabilityBinding {
        capability_proof_ref: proofset_ref,
        holder_uid: 1000,
        holder_unit_ref: "aspen-agent.service".to_string(),
        requested_port: "molten.fabric.control.v1".to_string(),
    };

    // Positive: kernel provenance + admitted capability proofset mints witness + receipt.
    let (witness, receipt) = admit_local_unix_peer_authority(&policy, &LocalPeerAuthorityRequest {
        observation: obs.clone(),
        capability_binding: binding.clone(),
        proofset: Some(proofset.clone()),
        capability_request: Some(cap_req.clone()),
    })
    .expect("valid local peer authority admits");
    assert_eq!(witness.verified_uid(), 1000);
    assert_eq!(witness.verified_gid(), 1000);
    assert_eq!(witness.socket_generation(), 7);
    assert_eq!(receipt.holder_ref, holder_ref);

    // Negative 1: Loopback HTTP forbidden in Enforce.
    assert_eq!(
        validate_local_listener_binding_policy(
            molten_core::fabric_transport::local_unix_peercred::LocalListenerBindingKind::LoopbackHttpLegacy,
            molten_core::fabric_transport::local_unix_peercred::LocalTransportEnforcementMode::Enforce
        ),
        Err(LocalPeerAuthorityError::TransportPolicyDenied(
            molten_core::fabric_transport::local_unix_peercred::LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce
        ))
    );

    // Negative 2: OS peer credentials alone (no capability proofset) NEVER grant ambient authority.
    assert_eq!(
        admit_local_unix_peer_authority(&policy, &LocalPeerAuthorityRequest {
            observation: obs.clone(),
            capability_binding: binding.clone(),
            proofset: None,
            capability_request: None,
        }),
        Err(LocalPeerAuthorityError::AmbientOsIdentityForbidden)
    );

    // Negative 3: GID mismatch denies fail-closed.
    let mut bad_gid = obs.clone();
    bad_gid.gid = 2000;
    assert_eq!(
        admit_local_unix_peer_authority(&policy, &LocalPeerAuthorityRequest {
            observation: bad_gid,
            capability_binding: binding.clone(),
            proofset: Some(proofset.clone()),
            capability_request: Some(cap_req.clone()),
        }),
        Err(LocalPeerAuthorityError::GidNotAdmitted {
            expected: 1000,
            actual: 2000
        })
    );

    // Negative 4: Stale socket generation denies fail-closed.
    let mut stale_gen = obs.clone();
    stale_gen.socket_generation = 6;
    assert_eq!(
        admit_local_unix_peer_authority(&policy, &LocalPeerAuthorityRequest {
            observation: stale_gen,
            capability_binding: binding.clone(),
            proofset: Some(proofset.clone()),
            capability_request: Some(cap_req.clone()),
        }),
        Err(LocalPeerAuthorityError::TransportPolicyDenied(
            molten_core::fabric_transport::local_unix_peercred::LocalPeerCredIssue::StaleSocketGeneration
        ))
    );

    // Negative 5: Proofset holder_ref mismatch denies fail-closed.
    let (other_proofset, other_req) = sample_capability_pair("fabric-control", &b3('e'), &b3('b'), 100);
    assert_eq!(
        admit_local_unix_peer_authority(&policy, &LocalPeerAuthorityRequest {
            observation: obs,
            capability_binding: binding,
            proofset: Some(other_proofset),
            capability_request: Some(other_req),
        }),
        Err(LocalPeerAuthorityError::HolderRefMismatch)
    );
}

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

// r[verify molten.authority.two_phase_audit_to_enforce_rollout]
// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn t6_t8_two_phase_audit_to_enforce_requires_clean_soak_and_offline_break_glass_drill_with_rollback() {
    let now_secs = 1_700_000_000;
    let policy = ZeroTrustRolloutPolicy {
        cohort_id: "prod-fleet-a".to_string(),
        target_generation: 9,
        min_soak_duration_secs: 3_600,
        max_receipt_age_secs: 86_400,
    };
    let mut machine = ZeroTrustRolloutMachine::new(policy).expect("init in Audit");
    assert_eq!(machine.phase(), RolloutPhase::Audit);

    // In Audit phase, legacy surfaces emit shadow-mode migration audit receipts without breaking
    // traffic.
    assert!(matches!(
        machine.evaluate_legacy_surface(LegacySurfaceKind::LoopbackHttp, "caller-1"),
        LegacySurfaceEvaluation::ShadowAuditAllowed(ref r) if r.decision == "shadow-audit"
    ));

    let clean_soak = AuditSoakReceipt {
        cohort_id: "prod-fleet-a".to_string(),
        target_generation: 9,
        soak_duration_secs: 7_200,
        unmigrated_critical_callers: 0,
        recorded_at_secs: now_secs - 60,
        receipt_ref: b3('a'),
    };
    let drill_claim = BreakGlassDrillReceiptClaim {
        node_id: "node-01".to_string(),
        cohort_id: "prod-fleet-a".to_string(),
        target_generation: 9,
        receipt_ref: b3('b'),
        capability_ref: b3('c'),
        recovery_method: "offline-2-of-4-shares".to_string(),
        ttl_secs: 300,
        is_delegable: false,
        requires_network: false,
        requires_raft_quorum: false,
        mandatory_kek_rotation_required: true,
        recorded_at_secs: now_secs - 120,
    };

    // Unwired break-glass verifier denies fail-closed; online drill receipt denies fail-closed!
    assert_eq!(
        verify_break_glass_drill_receipt(&drill_claim, &UnwiredBreakGlassDrillVerifier, now_secs),
        Err(ThresholdWitnessError::UnwiredBreakGlassDrillVerifier)
    );
    let mut online_drill = drill_claim.clone();
    online_drill.requires_network = true;
    assert_eq!(
        verify_break_glass_drill_receipt(&online_drill, &TestBreakGlassVerifier, now_secs),
        Err(ThresholdWitnessError::BreakGlassViolatesOfflineInvariant)
    );

    let drill_witness =
        verify_break_glass_drill_receipt(&drill_claim, &TestBreakGlassVerifier, now_secs).expect("valid offline drill");

    // Negative 1: Missing break-glass drill denies Enforce promotion; cohort remains in Audit!
    assert_eq!(
        machine.promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: Some(&clean_soak),
            threshold_waiver: None,
            break_glass_drill: None,
            now_secs,
        }),
        Err(RolloutTransitionError::MissingBreakGlassDrillWitness)
    );
    assert_eq!(machine.phase(), RolloutPhase::Audit);

    // Negative 2: Missing soak receipt denies Enforce promotion.
    assert_eq!(
        machine.promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: None,
            threshold_waiver: None,
            break_glass_drill: Some(&drill_witness),
            now_secs,
        }),
        Err(RolloutTransitionError::MissingAuditSoakReceipt)
    );

    // Negative 3: Unmigrated critical callers without 2-of-4 waiver denies Enforce promotion.
    let mut dirty_soak = clean_soak.clone();
    dirty_soak.unmigrated_critical_callers = 2;
    assert_eq!(
        machine.promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: Some(&dirty_soak),
            threshold_waiver: None,
            break_glass_drill: Some(&drill_witness),
            now_secs,
        }),
        Err(RolloutTransitionError::UnmigratedCriticalCallersRequireThresholdWaiver { count: 2 })
    );

    // Positive: Both clean soak AND verified offline break-glass drill promote Audit -> Enforce!
    let promoted = machine
        .promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: Some(&clean_soak),
            threshold_waiver: None,
            break_glass_drill: Some(&drill_witness),
            now_secs,
        })
        .expect("valid prerequisites promote to Enforce");
    assert_eq!(machine.phase(), RolloutPhase::Enforce);
    assert_eq!(promoted.from_phase, RolloutPhase::Audit);
    assert_eq!(promoted.to_phase, RolloutPhase::Enforce);
    assert_eq!(promoted.soak_receipt_ref.as_deref(), Some(clean_soak.receipt_ref.as_str()));
    assert_eq!(promoted.break_glass_drill_witness_ref.as_deref(), Some(drill_witness.witness_ref()));

    // In Enforce, legacy loopback HTTP, standing credentials, classical-only, and .unpkg ALL deny!
    for surface in [
        LegacySurfaceKind::LoopbackHttp,
        LegacySurfaceKind::StandingCredential,
        LegacySurfaceKind::ClassicalOnlyHandshake,
        LegacySurfaceKind::UnprovedUnpkgBundle,
        LegacySurfaceKind::SingleKeyRootAuthority,
    ] {
        assert!(matches!(
            machine.evaluate_legacy_surface(surface, "caller-1"),
            LegacySurfaceEvaluation::EnforcedDenied(ref r) if r.decision == "deny-enforced"
        ));
    }

    // Controlled emergency rollback via 2-of-4 threshold witness transitions Enforce -> Audit.
    let rollback_claim = ThresholdRootApprovalClaim {
        action: ThresholdRootAction::RolloutEmergencyRollback,
        cohort_id: "prod-fleet-a".to_string(),
        target_generation: 9,
        primary_pocket_anchor: RootCustodyDomain::IphoneSecureEnclaveFaceId,
        participating_domains: alloc::vec![
            RootCustodyDomain::IphoneSecureEnclaveFaceId,
            RootCustodyDomain::PhysicalFido2YubiKey,
        ],
        quorum_receipt_ref: b3('d'),
        recorded_at_secs: now_secs,
    };
    let rollback_witness = admit_threshold_root_quorum_witness(&rollback_claim, &TestThresholdVerifier, now_secs + 10)
        .expect("2-of-4 rollback witness");
    let rolled_back = machine
        .emergency_rollback_to_audit(RolloutRollbackAuthorization::ThresholdQuorum(&rollback_witness), now_secs + 10)
        .expect("emergency rollback succeeds");
    assert_eq!(machine.phase(), RolloutPhase::Audit);
    assert_eq!(rolled_back.to_phase, RolloutPhase::Audit);
}

// r[verify molten.authority.npkg_v3_decision_gate_lowering]
#[test]
fn t9_npkg_v3_decision_gate_admits_proved_bundle_verifies_parity_and_denies_unpkg_or_tamper() {
    let kernel_digest = b3('1');
    let proof_bytes = b"NLD1-lean435-anti-lockout-and-non-escalation-transcript".to_vec();
    let valid_bundle = DecisionGateNpkgV3Bundle {
        schema: molten_core::fabric_transport::hybrid_pq::NPKG_V3_BUNDLE_SCHEMA.to_string(),
        artifact_kind: molten_core::fabric_transport::hybrid_pq::BundleArtifactKind::NpkgV3,
        bundle_digest_ref: b3('2'),
        proof_format_magic: molten_core::fabric_transport::hybrid_pq::NPKG_V3_PROOF_MAGIC.to_string(),
        proof_digest_ref: compute_nld1_proof_digest_ref(&proof_bytes),
        proof_bytes,
        lean_kernel_version: molten_core::fabric_transport::hybrid_pq::NO_STD_LEAN_KERNEL_VERSION.to_string(),
        lean_kernel_digest_ref: kernel_digest.clone(),
        arch_slices: alloc::vec![
            molten_core::fabric_transport::hybrid_pq::TargetArchSlice::X86_64,
            molten_core::fabric_transport::hybrid_pq::TargetArchSlice::Aarch64
        ],
        proved_theorems: REQUIRED_DECISION_GATE_LEAN_THEOREMS.iter().map(|s| (*s).to_string()).collect(),
    };
    let kernel_port = TestLeanKernelPort {
        elapsed_us: 1_200,
        drop_theorem: None,
    };

    // Unwired NoStdLeanKernel port denies fail-closed.
    assert_eq!(
        admit_decision_gate_npkg_v3_bundle(&valid_bundle, &kernel_digest, &UnwiredNoStdLeanKernelPort),
        Err(NpkgGateError::UnwiredLeanKernelPort)
    );

    // Positive: Activate verified .npkg v3 bundle and verify Rust-vs-.npkg v3 decision parity!
    let mut controller = DecisionGateKernelController::new();
    let active = controller
        .try_activate(&valid_bundle, &kernel_digest, &kernel_port)
        .expect("valid .npkg v3 bundle admits")
        .clone();
    assert!(active.receipt().within_target_budget);
    assert_eq!(active.receipt().non_claims, NPKG_V3_DECISION_GATE_NON_CLAIMS);
    verify_rust_vs_npkg_decision_parity(&active, &MatchingLoweredEvaluator).expect("exact parity");

    // Negative 1: Divergent lowered evaluator denies with exact DecisionParityDivergence.
    assert_eq!(
        verify_rust_vs_npkg_decision_parity(&active, &DivergentLoweredEvaluator),
        Err(NpkgGateError::DecisionParityDivergence {
            probe_id: "lease-over-ttl-901s",
            expected: DecisionGateOutcome::Deny,
            actual: DecisionGateOutcome::Admit,
        })
    );

    // Negative 2: Unproved .unpkg bundle denies fail-closed without replacing active kernel!
    let mut unpkg = valid_bundle.clone();
    unpkg.artifact_kind = molten_core::fabric_transport::hybrid_pq::BundleArtifactKind::UnpkgUnproved;
    assert_eq!(
        controller.try_activate(&unpkg, &kernel_digest, &kernel_port),
        Err(NpkgGateError::UnprovedUnpkgRejected)
    );
    assert_eq!(
        controller.active_bundle().map(AdmittedDecisionGateBundle::bundle_digest_ref),
        Some(b3('2').as_str())
    );
    assert!(controller.static_break_glass_recovery_available());

    // Negative 3: Tampered NLD1 proof bytes deny fail-closed!
    let mut tampered = valid_bundle.clone();
    tampered.proof_bytes[0] ^= 0xFF;
    assert_eq!(
        controller.try_activate(&tampered, &kernel_digest, &kernel_port),
        Err(NpkgGateError::TamperedNld1Proof)
    );

    // Negative 4: Missing Anti-Lockout theorem denies fail-closed!
    let missing_thm_port = TestLeanKernelPort {
        elapsed_us: 1_200,
        drop_theorem: Some("aspen.authority.anti_lockout_break_glass_local_recovery"),
    };
    assert_eq!(
        controller.try_activate(&valid_bundle, &kernel_digest, &missing_thm_port),
        Err(NpkgGateError::MissingRequiredLeanTheorem("aspen.authority.anti_lockout_break_glass_local_recovery"))
    );

    // Negative 5: Replay budget exceeded denies fail-closed!
    let slow_port = TestLeanKernelPort {
        elapsed_us: molten_core::fabric_transport::hybrid_pq::MAX_NLD1_REPLAY_BUDGET_US + 1,
        drop_theorem: None,
    };
    assert_eq!(
        controller.try_activate(&valid_bundle, &kernel_digest, &slow_port),
        Err(NpkgGateError::Nld1ReplayBudgetExceeded {
            elapsed_us: molten_core::fabric_transport::hybrid_pq::MAX_NLD1_REPLAY_BUDGET_US + 1,
            max_us: molten_core::fabric_transport::hybrid_pq::MAX_NLD1_REPLAY_BUDGET_US,
        })
    );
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

    let req = AutoContainmentPolicyAuthorityRequest {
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
    };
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
