//! Unit, parity, and live loopback `AF_UNIX` tests for host-side Zero-Trust & Continuity adapters
//! wired directly to `molten-capability-authority-core`, `molten-retention-core`,
//! `molten-service-fsm-core`, and `molten-vault-core`.

use molten_capability_authority_core::zero_trust::HardwareAttestationVerifierPort;
use molten_capability_authority_core::zero_trust::ThresholdApprovalVerifierPort;
use molten_retention_core::continuity_holds::RetentionAuthorityVerifierPort;

use super::*;

const REF_A: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const REF_B: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const REF_C: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const REF_D: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const REF_E: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
const REF_F: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";

fn cref(raw: &str) -> molten_preserves_core::identity::ContentRef {
    molten_preserves_core::identity::ContentRef::parse(raw).expect("valid blake3 content ref")
}

fn hex_32(bytes: &[u8; 32]) -> String {
    const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(char::from(HEX_LOWER[usize::from(b >> 4)]));
        out.push(char::from(HEX_LOWER[usize::from(b & 0x0f)]));
    }
    out
}

// ---------------------------------------------------------------------------
// 0. Cross-core parity guard (#153 minor a + #156 bonus)
// ---------------------------------------------------------------------------

// r[verify linux_ebpf_observability.protected_rescue_allowlist]
// r[verify molten.authority.ephemeral_hardware_attested_leases]
#[test]
fn protected_rescue_allowlist_and_zero_trust_constants_match_across_pure_cores() {
    let auth_allowlist = molten_capability_authority_core::zero_trust::PROTECTED_RESCUE_ALLOWLIST;
    let fsm_allowlist = molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST;
    assert_eq!(auth_allowlist.len(), 7);
    assert_eq!(fsm_allowlist.len(), 7);
    for (auth_entry, fsm_entry) in auth_allowlist.iter().zip(fsm_allowlist.iter()) {
        assert_eq!(auth_entry.rescue_id, fsm_entry.rescue_id);
        assert_eq!(auth_entry.cgroup_prefix, fsm_entry.cgroup_prefix);
        assert_eq!(auth_entry.required_store_prefix, fsm_entry.required_store_prefix);
        assert_eq!(auth_entry.required_store_binary_suffix, fsm_entry.required_store_binary_suffix);
        match (auth_entry.unit_match, fsm_entry.unit_match) {
            (
                molten_capability_authority_core::zero_trust::ProtectedRescueUnitMatch::Exact(a),
                molten_service_fsm_core::auto_containment::ProtectedUnitMatch::Exact(b),
            ) => assert_eq!(a, b),
            (
                molten_capability_authority_core::zero_trust::ProtectedRescueUnitMatch::Prefix(a),
                molten_service_fsm_core::auto_containment::ProtectedUnitMatch::Prefix(b),
            ) => assert_eq!(a, b),
            other => panic!("unit_match drift for {}: {other:?}", auth_entry.rescue_id),
        }
    }
    assert_eq!(
        molten_capability_authority_core::zero_trust::MAX_CONTAINMENT_REVOCATION_SLO_MS,
        MAX_CONTAINMENT_REVOCATION_SLO_MS
    );
    assert_eq!(molten_capability_authority_core::zero_trust::MAX_CONTAINMENT_REVOCATION_SLO_MS, 100);
    assert_eq!(
        molten_capability_authority_core::zero_trust::MAX_EPHEMERAL_LEASE_TTL_SECS,
        molten_vault_core::BREAK_GLASS_MAX_RECOVERY_TTL_SECS
    );
    assert_eq!(molten_capability_authority_core::zero_trust::MAX_EPHEMERAL_LEASE_TTL_SECS, 900);
}

// ---------------------------------------------------------------------------
// 1. Linux AF_UNIX SO_PEERCRED / SO_PEERPIDFD host adapter tests (t2)
// ---------------------------------------------------------------------------

#[cfg(unix)]
struct VerifiedLiveProcfsPidfdPort;

#[cfg(unix)]
impl PeerPidfdVerifierPort for VerifiedLiveProcfsPidfdPort {
    fn resolve_provenance(&self, uid: u32, gid: u32, pid: u32) -> Result<PeerCgroupProvenance, LocalUnixHostError> {
        let (cgroup_class_ref, systemd_unit_ref) = inspect_linux_procfs_peer_provenance(uid, gid, pid)?;
        Ok(PeerCgroupProvenance {
            cgroup_class_ref,
            systemd_unit_ref,
            auth_mechanism: molten_core::fabric_transport::LocalPeerAuthMechanism::SoPeerCredAndPidfd,
            is_pidfd_verified: true,
        })
    }
}

#[cfg(unix)]
fn expect_unix_peercred_denial(
    sock_path: &std::path::Path,
    admit: impl FnOnce() -> Result<
        (std::os::unix::net::UnixStream, molten_core::fabric_transport::LocalPeerAdmissionReceipt),
        LocalUnixHostError,
    >,
    expected_issue: molten_core::fabric_transport::LocalPeerCredIssue,
) {
    let client_path = sock_path.to_path_buf();
    let client_thread = std::thread::spawn(move || std::os::unix::net::UnixStream::connect(client_path));
    let err = admit().expect_err("expected AF_UNIX peercred denial");
    let _client_stream = client_thread.join().expect("join client").expect("client connect");
    assert_eq!(err, LocalUnixHostError::Policy(expected_issue));
}

// r[verify molten.fabric_transport.local_unix_peercred_transport]
#[cfg(unix)]
#[test]
fn host_af_unix_listener_admits_real_peercred_and_rejects_loopback_and_unverified_pidfd() {
    let temp = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("tempdir");
    let pid = std::process::id();
    let (self_uid, self_gid) = {
        let (a, b) = std::os::unix::net::UnixStream::pair().expect("unix pair");
        let cred = a.peer_cred().expect("peer_cred on unix pair");
        drop(b);
        (cred.uid, cred.gid)
    };
    let (cgroup, unit) = inspect_linux_procfs_peer_provenance(self_uid, self_gid, pid)
        .expect("live procfs provenance on current process");

    let policy = molten_core::fabric_transport::LocalPeerAdmissionPolicy {
        profile_id: molten_core::fabric_transport::LOCAL_UNIX_PEERCRED_PROFILE.to_owned(),
        allowed_uids: vec![self_uid],
        allowed_cgroup_prefixes: vec![cgroup.clone()],
        allowed_units: vec![unit.clone()],
        expected_socket_generation: 3,
        requires_pidfd_verification: true,
        enforcement_mode: molten_core::fabric_transport::LocalTransportEnforcementMode::Enforce,
    };

    let sock_dir = std::env::temp_dir().join(format!("molten-host-unix-test-{pid}-{}", temp.open_dir(".").is_ok()));
    std::fs::create_dir_all(&sock_dir).expect("create sock dir");
    let sock_path = sock_dir.join("control.sock");
    if let Err(err) = std::fs::remove_file(&sock_path) {
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound, "remove stale socket: {err}");
    }

    let loopback_err = LocalUnixPeerCredListener::bind(
        &sock_path,
        molten_core::fabric_transport::LocalListenerBindingKind::LoopbackHttpLegacy,
        policy.clone(),
    )
    .expect_err("loopback HTTP forbidden in Enforce");
    assert_eq!(
        loopback_err,
        LocalUnixHostError::Policy(molten_core::fabric_transport::LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce)
    );

    let listener = LocalUnixPeerCredListener::bind(
        &sock_path,
        molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred,
        policy,
    )
    .expect("bind AF_UNIX listener");
    let client_path = sock_path.clone();
    let client_thread = std::thread::spawn(move || std::os::unix::net::UnixStream::connect(client_path));

    let capability = molten_core::fabric_transport::LocalPeerCapabilityBinding {
        capability_proof_ref: REF_A.to_owned(),
        holder_uid: self_uid,
        holder_unit_ref: unit.clone(),
        requested_port: String::from("molten.fabric.control.v1"),
    };
    let (_server_stream, receipt) = listener
        .accept_and_admit(3, &capability, &VerifiedLiveProcfsPidfdPort)
        .expect("verified live AF_UNIX peer admits");
    let _client_stream = client_thread.join().expect("join client").expect("client connect");
    assert_eq!(receipt.verified_uid, self_uid);
    assert_eq!(receipt.systemd_unit_ref, unit);
    assert_eq!(receipt.socket_generation, 3);

    // Honest non-claim: ProcfsPeerProvenanceInspector reports SoPeerCredOnly -> fails closed!
    expect_unix_peercred_denial(
        &sock_path,
        || listener.accept_and_admit(3, &capability, &ProcfsPeerProvenanceInspector),
        molten_core::fabric_transport::LocalPeerCredIssue::MissingPidfdVerification,
    );

    // Stale generation denies fail-closed.
    expect_unix_peercred_denial(
        &sock_path,
        || listener.accept_and_admit(2, &capability, &VerifiedLiveProcfsPidfdPort),
        molten_core::fabric_transport::LocalPeerCredIssue::StaleSocketGeneration,
    );

    std::fs::remove_dir_all(&sock_dir).expect("cleanup sock dir");
}

// ---------------------------------------------------------------------------
// 2. Continuity GC-root hold coordination using canonical retention witness (t7)
// ---------------------------------------------------------------------------

struct TestWiredRetentionVerifier;

impl RetentionAuthorityVerifierPort for TestWiredRetentionVerifier {
    fn is_authority_verifier_wired(&self) -> bool {
        true
    }

    fn verify_retention_authority(
        &self,
        _claim: &molten_retention_core::continuity_holds::RetentionAuthorityClaim,
        _now_tick: u64,
    ) -> core::result::Result<(), molten_retention_core::continuity_holds::RetentionAuthorityError> {
        Ok(())
    }
}

// r[verify molten.world_commit.continuity_snapshot_retention]
// r[verify molten.world_commit.mantle_cas_gc_root_coordination]
#[test]
fn host_gc_root_coordinator_uses_canonical_retention_witness_and_enforces_release() {
    let dir = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("cap tempdir");
    let reopened = dir.open_dir(".").expect("open cap dir");
    let mut coord = HostContinuityGcRootCoordinator::with_cap_dir(reopened);

    let hold_name = String::from("workspace-continuity-snap-1");
    let register_claim = molten_retention_core::continuity_holds::RetentionAuthorityClaim {
        action: molten_retention_core::continuity_holds::RetentionAuthorityAction::RegisterHold,
        actor_ref: cref(REF_A),
        authority_grant_ref: cref(REF_B),
        target_hold_name: hold_name.clone(),
        target_hold_ref: None,
        policy_refs: vec![cref(REF_B)],
        evidence_refs: vec![cref(REF_C)],
        granted_at_tick: 1,
        expires_at_tick: 500,
    };

    // Unwired default verifier MUST fail closed!
    assert_eq!(
        molten_retention_core::continuity_holds::admit_retention_authority(
            &register_claim,
            &molten_retention_core::continuity_holds::UnwiredRetentionAuthorityVerifier,
            10
        ),
        Err(molten_retention_core::continuity_holds::RetentionAuthorityError::UnwiredAuthorityVerifier)
    );

    let reg_witness = molten_retention_core::continuity_holds::admit_retention_authority(
        &register_claim,
        &TestWiredRetentionVerifier,
        10,
    )
    .expect("canonical retention authority witness");

    let hold_input = HostSnapshotHoldInput {
        hold_name: hold_name.clone(),
        commit_ref: cref(REF_D),
        prolly_root_ref: cref(REF_E),
        prolly_subtree_refs: vec![],
        mantle_blob_refs: vec![
            molten_retention_core::continuity_holds::MantleCasBlobRef::parse(REF_F, None, 4096).expect("blob ref"),
        ],
        retention_class: String::from("replay-snapshot"),
        owner_ref: cref(REF_A),
        policy_refs: vec![cref(REF_B)],
        expires_at_tick: 1_000,
    };

    assert_eq!(coord.register_hold(None, &hold_input, 10), Err(HostGcHoldError::MissingAuthorityWitness));

    let reg = coord.register_hold(Some(reg_witness), &hold_input, 10).expect("register hold");
    assert!(dir.exists(CONTINUITY_GC_ROOT_MANIFEST_FILENAME));

    let sweep = coord.evaluate_sweep(&[cref(REF_D), cref(REF_F), cref(REF_B)]);
    assert_eq!(sweep.protected_refs, vec![cref(REF_D), cref(REF_F)]);
    assert_eq!(sweep.sweep_eligible_refs, vec![cref(REF_B)]);

    // Unauthorized release denies and preserves pin.
    let unauth_err = coord
        .release_hold(None, &hold_name, reg.hold_ref.clone(), cref(REF_A), 20)
        .expect_err("unauthorized release must deny");
    assert!(matches!(
        unauth_err,
        HostGcHoldError::ReleaseDenied { ref reason, .. } if reason == "missing-retention-authority"
    ));
    assert!(coord.ledger().active_hold(&hold_name).is_some());

    // Release witness bound to stale hold_ref denies and preserves pin.
    let stale_release_witness = molten_retention_core::continuity_holds::admit_retention_authority(
        &molten_retention_core::continuity_holds::RetentionAuthorityClaim {
            action: molten_retention_core::continuity_holds::RetentionAuthorityAction::ReleaseHold,
            actor_ref: cref(REF_A),
            authority_grant_ref: cref(REF_B),
            target_hold_name: hold_name.clone(),
            target_hold_ref: Some(cref(REF_B)),
            policy_refs: vec![cref(REF_B)],
            evidence_refs: vec![cref(REF_C)],
            granted_at_tick: 1,
            expires_at_tick: 500,
        },
        &TestWiredRetentionVerifier,
        25,
    )
    .expect("stale release witness");
    let stale_err = coord
        .release_hold(Some(stale_release_witness), &hold_name, cref(REF_B), cref(REF_A), 25)
        .expect_err("stale hold ref must deny");
    assert!(matches!(
        stale_err,
        HostGcHoldError::ReleaseDenied { ref reason, .. } if reason == "stale-hold-ref"
    ));

    // Exact canonical ReleaseHold witness succeeds and clears pin.
    let valid_release_witness = molten_retention_core::continuity_holds::admit_retention_authority(
        &molten_retention_core::continuity_holds::RetentionAuthorityClaim {
            action: molten_retention_core::continuity_holds::RetentionAuthorityAction::ReleaseHold,
            actor_ref: cref(REF_A),
            authority_grant_ref: cref(REF_B),
            target_hold_name: hold_name.clone(),
            target_hold_ref: Some(reg.hold_ref.clone()),
            policy_refs: vec![cref(REF_B)],
            evidence_refs: vec![cref(REF_C)],
            granted_at_tick: 1,
            expires_at_tick: 500,
        },
        &TestWiredRetentionVerifier,
        30,
    )
    .expect("valid release witness");
    let rel = coord
        .release_hold(Some(valid_release_witness), &hold_name, reg.hold_ref, cref(REF_A), 30)
        .expect("authorized release succeeds");
    assert_eq!(rel.decision, "pass");
    assert!(coord.ledger().active_hold(&hold_name).is_none());
}

// ---------------------------------------------------------------------------
// 3. Vault Break-Glass -> Authority Drill Witness -> ZeroTrustRolloutMachine (t7, t8)
// ---------------------------------------------------------------------------

struct TestWiredThresholdVerifier;

impl ThresholdApprovalVerifierPort for TestWiredThresholdVerifier {
    fn is_threshold_verifier_wired(&self) -> bool {
        true
    }

    fn verify_threshold_quorum(
        &self,
        _claim: &molten_capability_authority_core::zero_trust::ThresholdRootApprovalClaim,
        _now_secs: u64,
    ) -> core::result::Result<(), molten_capability_authority_core::zero_trust::ThresholdWitnessError> {
        Ok(())
    }
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
// r[verify molten.authority.two_phase_audit_to_enforce_rollout]
#[test]
fn host_break_glass_vault_machine_mints_canonical_witness_and_drives_rollout_machine() {
    let dir = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("cap tempdir");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x5A; 32]);
    let shares = molten_vault_core::split_root_kek_two_of_four(&kek, &[0xAB; 32]).expect("split 2-of-4 KEK");
    let anchor = molten_vault_core::SealedLocalRecoveryAnchor {
        schema: molten_vault_core::SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA.to_owned(),
        node_id: String::from("node-alpha"),
        generation: 7,
        kek_commitment_blake3: hex_32(&molten_vault_core::compute_kek_commitment(kek.as_bytes())),
        admitted_hardware_keys: Vec::new(),
    };

    let mut bg_adapter =
        HostBreakGlassLocalAdapter::new(anchor, Some(dir.open_dir(".").expect("open dir"))).expect("adapter init");
    assert!(!bg_adapter.requires_network());
    assert!(!bg_adapter.requires_raft_quorum());

    let mut controller = HostZeroTrustRolloutController::new(ZeroTrustRolloutPolicy {
        cohort_id: String::from("cohort-home"),
        target_generation: 7,
        min_soak_duration_secs: 60,
        max_receipt_age_secs: 3_600,
    })
    .expect("rollout controller starts in Audit");
    assert_eq!(controller.phase(), RolloutPhase::Audit);
    assert_eq!(
        controller.local_transport_mode(),
        molten_core::fabric_transport::LocalTransportEnforcementMode::Audit
    );

    // Shadow-audit allows legacy surfaces in Audit mode without breaking traffic.
    assert!(matches!(
        controller.evaluate_legacy_surface(LegacySurfaceKind::LoopbackHttp, "legacy-ctl"),
        LegacySurfaceEvaluation::ShadowAuditAllowed(_)
    ));
    assert!(
        controller
            .check_local_listener_binding(molten_core::fabric_transport::LocalListenerBindingKind::LoopbackHttpLegacy)
            .is_ok()
    );

    // Execute real zero-network, zero-Raft 2-of-4 offline Break-Glass drill via molten-vault-core!
    let now_secs = 1_700_000_200_u64;
    let drill_exec = bg_adapter
        .execute_drill_and_mint_witness(
            "cohort-home",
            &molten_vault_core::BreakGlassRecoveryRequest {
                actor: String::from("britton"),
                reason: String::from("pre-enforce-offline-recovery-drill"),
                requested_scopes: vec![
                    molten_vault_core::BreakGlassRecoveryScope::Unseal,
                    molten_vault_core::BreakGlassRecoveryScope::Repair,
                ],
                requested_ttl_secs: 600,
                is_delegation_requested: false,
                prev_audit_receipt_ref: bg_adapter.prev_audit_receipt_ref(),
                now_ms: now_secs * 1_000,
                proof: molten_vault_core::BreakGlassRecoveryProof::OfflineTwoOfFourShares {
                    shares: vec![shares[2].clone(), shares[3].clone()],
                },
            },
            &molten_vault_core::BreakGlassRecoveryPorts::fail_closed_unwired(),
            now_secs + 10,
        )
        .expect("offline 2-of-4 break-glass drill verifies and mints canonical witness");
    assert!(dir.exists(HOST_BREAK_GLASS_PENDING_LOG));
    assert_eq!(bg_adapter.audit_chain().len(), 1);

    // Planted negative: tampered audit receipt MUST fail verify_break_glass_audit_chain!
    let mut tampered_chain = bg_adapter.audit_chain().to_vec();
    tampered_chain[0].reason = String::from("tampered-reason");
    let fake_key = molten_vault_core::CapabilityAuthorityKey::from_bytes([0x11; 32]);
    let tamper_err = HostBreakGlassLocalAdapter::verify_audit_chain_and_mint_witness_for_test(
        "cohort-home",
        &tampered_chain,
        &drill_exec.vault_outcome.capability,
        &fake_key,
        now_secs + 10,
    )
    .expect_err("tampered audit chain must deny");
    assert!(matches!(
        tamper_err,
        HostBreakGlassError::AuthorityWitness(
            molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(_)
        )
    ));

    // Planted negative: wrong signing key (forged capability MAC) MUST fail verify_capability_token!
    let forged_mac_err = HostBreakGlassLocalAdapter::verify_audit_chain_and_mint_witness_for_test(
        "cohort-home",
        bg_adapter.audit_chain(),
        &drill_exec.vault_outcome.capability,
        &fake_key,
        now_secs + 10,
    )
    .expect_err("wrong capability MAC key must deny");
    assert!(matches!(
        forged_mac_err,
        HostBreakGlassError::AuthorityWitness(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(ref msg))
            if msg.contains("capability token verification failed")
    ));

    // Context parity check: RECOVERY_CAP_KEY_CONTEXT derives the exact key molten-vault-core uses,
    // and any single-byte context drift immediately fails capability MAC verification.
    let exact_derived =
        molten_vault_core::CapabilityAuthorityKey::from_bytes(molten_preserves_core::kamacite_v2::domain_blake3_bytes(
            break_glass_host::RECOVERY_CAP_KEY_CONTEXT,
            kek.as_bytes(),
        ));
    assert!(
        HostBreakGlassLocalAdapter::verify_audit_chain_and_mint_witness_for_test(
            "cohort-home",
            bg_adapter.audit_chain(),
            &drill_exec.vault_outcome.capability,
            &exact_derived,
            now_secs + 10,
        )
        .is_ok()
    );
    let drifted_derived =
        molten_vault_core::CapabilityAuthorityKey::from_bytes(molten_preserves_core::kamacite_v2::domain_blake3_bytes(
            "aspen.vault.break-glass-local-recovery-cap.v2",
            kek.as_bytes(),
        ));
    let drift_err = HostBreakGlassLocalAdapter::verify_audit_chain_and_mint_witness_for_test(
        "cohort-home",
        bg_adapter.audit_chain(),
        &drill_exec.vault_outcome.capability,
        &drifted_derived,
        now_secs + 10,
    )
    .expect_err("drifted RECOVERY_CAP_KEY_CONTEXT must fail capability MAC");
    assert!(matches!(
        drift_err,
        HostBreakGlassError::AuthorityWitness(molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(ref msg))
            if msg.contains("capability token verification failed")
    ));

    // Planted negative: promoting without soak receipt denies fail-closed.
    assert_eq!(
        controller.promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: None,
            threshold_waiver: None,
            break_glass_drill: Some(&drill_exec.drill_witness),
            now_secs: now_secs + 20,
        }),
        Err(RolloutTransitionError::MissingAuditSoakReceipt)
    );

    // Planted negative: promoting without break-glass drill witness denies fail-closed.
    let clean_soak = AuditSoakReceipt {
        cohort_id: String::from("cohort-home"),
        target_generation: 7,
        soak_duration_secs: 120,
        unmigrated_critical_callers: 0,
        recorded_at_secs: now_secs,
        receipt_ref: REF_C.to_owned(),
    };
    assert_eq!(
        controller.promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: Some(&clean_soak),
            threshold_waiver: None,
            break_glass_drill: None,
            now_secs: now_secs + 20,
        }),
        Err(RolloutTransitionError::MissingBreakGlassDrillWitness)
    );

    // Positive: Clean soak + canonical vault-verified drill witness promotes to Enforce!
    let promo = controller
        .promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: Some(&clean_soak),
            threshold_waiver: None,
            break_glass_drill: Some(&drill_exec.drill_witness),
            now_secs: now_secs + 20,
        })
        .expect("Audit -> Enforce succeeds");
    assert_eq!(promo.to_phase, RolloutPhase::Enforce);
    assert_eq!(controller.phase(), RolloutPhase::Enforce);
    assert_eq!(
        controller
            .check_local_listener_binding(molten_core::fabric_transport::LocalListenerBindingKind::LoopbackHttpLegacy),
        Err(molten_core::fabric_transport::LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce)
    );
    assert!(matches!(
        controller.evaluate_legacy_surface(LegacySurfaceKind::StandingCredential, "old-svc"),
        LegacySurfaceEvaluation::EnforcedDenied(_)
    ));

    // Positive: 2-of-4 threshold quorum emergency rollback returns to Audit cleanly.
    let rollback_witness = molten_capability_authority_core::zero_trust::admit_threshold_root_quorum_witness(
        &molten_capability_authority_core::zero_trust::ThresholdRootApprovalClaim {
            action: molten_capability_authority_core::zero_trust::ThresholdRootAction::RolloutEmergencyRollback,
            cohort_id: String::from("cohort-home"),
            target_generation: 7,
            primary_pocket_anchor:
                molten_capability_authority_core::zero_trust::RootCustodyDomain::IphoneSecureEnclaveFaceId,
            participating_domains: vec![
                molten_capability_authority_core::zero_trust::RootCustodyDomain::IphoneSecureEnclaveFaceId,
                molten_capability_authority_core::zero_trust::RootCustodyDomain::PhysicalFido2YubiKey,
            ],
            quorum_receipt_ref: REF_D.to_owned(),
            recorded_at_secs: now_secs + 25,
        },
        &TestWiredThresholdVerifier,
        now_secs + 30,
    )
    .expect("canonical 2-of-4 rollback witness");
    let rb = controller
        .emergency_rollback_to_audit(RolloutRollbackAuthorization::ThresholdQuorum(&rollback_witness), now_secs + 30)
        .expect("emergency rollback succeeds");
    assert_eq!(rb.to_phase, RolloutPhase::Audit);
    assert_eq!(controller.phase(), RolloutPhase::Audit);
}

// ---------------------------------------------------------------------------
// 4. Read-only eBPF bridge wired directly to service-fsm-core & authority witness
// ---------------------------------------------------------------------------

struct TestWiredHwAttestationVerifier;

impl HardwareAttestationVerifierPort for TestWiredHwAttestationVerifier {
    fn is_hardware_backed(&self) -> bool {
        true
    }

    fn verify_hardware_attestation(
        &self,
        _evidence: &molten_capability_authority_core::zero_trust::UntrustedHardwareAttestationEvidence,
        _expected_request_digest_ref: &str,
    ) -> core::result::Result<(), molten_capability_authority_core::zero_trust::HardwareAttestationError> {
        Ok(())
    }
}

#[derive(Default)]
struct TestQuarantinePort {
    quarantined: Vec<String>,
    mutate_bpf: bool,
}

impl HostUnitQuarantinePort for TestQuarantinePort {
    fn quarantine_unit(
        &mut self,
        unit_name: &str,
        cgroup_path: &str,
        authority_ref: &str,
    ) -> Result<HostUnitQuarantineReceipt, HostContainmentError> {
        self.quarantined.push(unit_name.to_owned());
        Ok(HostUnitQuarantineReceipt {
            unit_name: unit_name.to_owned(),
            cgroup_path: cgroup_path.to_owned(),
            authority_ref: authority_ref.to_owned(),
            is_frozen_and_isolated: true,
            mutated_bpf_loader_state: self.mutate_bpf,
            quarantine_receipt_ref: REF_E.to_owned(),
        })
    }
}

struct TestRevocationPort {
    calls: u64,
    propagation_ms: u64,
}

impl HostContainmentRevocationPort for TestRevocationPort {
    fn revoke_unit_capabilities(
        &mut self,
        plan: &ContainmentActionPlan,
    ) -> Result<HostContainmentRevocationReceipt, HostContainmentError> {
        self.calls = self.calls.saturating_add(1);
        Ok(HostContainmentRevocationReceipt {
            plan_ref: plan.plan_ref.clone(),
            revoked_capability_count: plan.revoke_lease_refs.len() as u64,
            fenced_stream_count: plan.fence_stream_refs.len() as u64,
            retracted_assertion_count: plan.retract_assertion_refs.len() as u64,
            observed_propagation_ms: self.propagation_ms,
            revocation_receipt_ref: REF_F.to_owned(),
        })
    }
}

fn b3_seed(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

fn connected_ebpf_stream() -> crate::observability::LinuxHostObservationStream {
    let obs = molten_core::fabric_observability::ObservationProfile {
        schema: String::from(molten_core::fabric_observability::OBSERVATION_PROFILE_SCHEMA),
        profile_id: String::from("ebpf-live"),
        profile_ref: b3_seed(1),
        bounds: molten_core::fabric_observability::ObservationBounds {
            max_descriptors: 6,
            max_labels_per_sample: 1,
            max_label_name_bytes: 32,
            max_label_value_bytes: 64,
            max_series: 6,
            max_events: 1,
            max_event_detail_bytes: 128,
            max_queued_bytes: 4096,
            max_snapshots: 1,
            max_scan_items: 1,
            max_findings: 1,
            max_diagnostics: 1,
            min_export_interval_ticks: 1,
        },
        redaction_rules: Vec::new(),
        non_claims: molten_core::fabric_observability::REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    };
    let binding = molten_core::fabric_observability::EbpfBinding {
        machine: String::from("aspen1"),
        generation: String::from("gen-1"),
        pack: format!("onix:blake3:bpf-pack:{:064x}", 20),
        program: b3_seed(21),
        object: b3_seed(22),
        kernel: format!("onix:blake3:kernel-build:{:064x}", 23),
        btf: b3_seed(24),
        schema: String::from(molten_core::fabric_observability::EBPF_WINDOW_SCHEMA),
        scope: b3_seed(3),
        accounting: b3_seed(26),
        adapter: b3_seed(27),
    };
    let ebpf_profile = molten_core::fabric_observability::EbpfProfile {
        binding: binding.clone(),
        mappings: vec![molten_core::fabric_observability::EbpfMapping {
            signal: molten_core::fabric_observability::EbpfSignal::Process,
            descriptor: molten_core::fabric_observability::MetricDescriptor {
                schema: String::from(molten_core::fabric_observability::METRIC_DESCRIPTOR_SCHEMA),
                descriptor_id: String::from("proc-0"),
                descriptor_ref: b3_seed(10),
                profile_ref: b3_seed(1),
                name: String::from("host_process_events"),
                unit: String::from("count"),
                kind: molten_core::fabric_observability::MetricKind::Counter,
                aggregation: molten_core::fabric_observability::MetricAggregation::Sum,
                allowed_label_names: Vec::new(),
                description: String::from("Bounded host process counter"),
            },
        }],
        max_records: 32,
        max_bytes: 4096,
        max_streams: 4,
        window_ticks: 10,
        freshness_ticks: 5,
        required: true,
    };
    let mut stream = crate::observability::LinuxHostObservationStream::new(obs, ebpf_profile, 16, 16);
    let window = molten_core::fabric_observability::EbpfWindow {
        schema: String::from(molten_core::fabric_observability::EBPF_WINDOW_SCHEMA),
        binding,
        generation: 1,
        start: 0,
        end: 10,
        records: vec![molten_core::fabric_observability::EbpfRecord {
            stream: 0,
            sequence: 0,
            tick: 5,
            signal: molten_core::fabric_observability::EbpfSignal::Process,
            value: 1,
        }],
        encoded_bytes: 128,
        accounting: Some(molten_core::fabric_observability::EbpfAccounting {
            attempts: 1,
            submitted: 1,
            producer_dropped: 0,
            consumer_dropped: 0,
            pending: 0,
        }),
        final_close_succeeded: true,
        cancelled: false,
        cross_stream_total_order_claimed: false,
    };
    let outcome = stream.ingest(crate::observability::EbpfFrameInput::Window {
        window: Box::new(window),
        context: molten_core::fabric_observability::ObservationContext {
            source_id: String::from("ebpf-live"),
            source_ref: b3_seed(2),
            profile_ref: b3_seed(1),
            scope: molten_core::fabric_observability::ClaimScope::LocalComponent,
            generation: 1,
            observed_tick: 10,
            valid_until_tick: 15,
            resource_ref: b3_seed(3),
            evidence_refs: vec![b3_seed(4)],
            non_claims: molten_core::fabric_observability::REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
        },
        now_tick: 10,
    });
    assert!(matches!(outcome, crate::observability::EbpfIngestOutcome::Projected {
        state: crate::observability::EbpfStreamState::Connected { generation: 1 },
        ..
    }));
    stream
}

fn mint_canonical_containment_witness(
    now_secs: u64,
) -> molten_capability_authority_core::zero_trust::AutoContainmentPolicyAuthorityWitness {
    let pins: Vec<molten_capability_authority_core::zero_trust::PinnedRescueDigestBinding> =
        molten_capability_authority_core::zero_trust::PROTECTED_RESCUE_ALLOWLIST
            .iter()
            .map(|entry| molten_capability_authority_core::zero_trust::PinnedRescueDigestBinding {
                rescue_id: entry.rescue_id.to_owned(),
                immutable_store_path: format!(
                    "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                    entry.rescue_id, entry.required_store_binary_suffix
                ),
                binary_digest_ref: REF_D.to_owned(),
            })
            .collect();
    let token = molten_capability_authority_core::credential::tokens::CapabilityToken {
        token_kind: String::from("authority-token"),
        issuer_ref: REF_A.to_owned(),
        holder_ref: REF_B.to_owned(),
        session_ref: REF_C.to_owned(),
        context_ref: REF_D.to_owned(),
        resource_ref: REF_E.to_owned(),
        ability: String::from(molten_capability_authority_core::zero_trust::CONTAINMENT_POLICY_AUTHORITY_ABILITY),
        scope: String::from("host:node-alpha"),
        attenuation: String::from("attenuated"),
        caveats: vec![String::from("hw-attested")],
        expires_at_tick: now_secs + 600,
        revoked_refs: Vec::new(),
        policy_refs: vec![REF_A.to_owned()],
        resource_refs: vec![REF_E.to_owned()],
        delegation_refs: vec![REF_F.to_owned()],
        evidence_refs: vec![REF_C.to_owned()],
    };
    let proofset = molten_capability_authority_core::credential::tokens::CapabilityProofset {
        holder_ref: REF_B.to_owned(),
        session_ref: REF_C.to_owned(),
        context_ref: REF_D.to_owned(),
        tokens: vec![token],
        policy_refs: vec![REF_A.to_owned()],
        resource_refs: vec![REF_E.to_owned()],
        revocation_refs: Vec::new(),
        evidence_refs: vec![REF_C.to_owned()],
    };
    let request = molten_capability_authority_core::zero_trust::AutoContainmentPolicyAuthorityRequest {
        policy_ref: REF_A.to_owned(),
        is_enabled: true,
        forbids_bpf_loader_mutation: true,
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: Vec::new(),
        pinned_rescue_digests: pins,
        revocation_slo_ms: 100,
        granted_at_secs: now_secs,
        expires_at_secs: now_secs + 600,
        authority_proofset: proofset,
        authority_request: molten_capability_authority_core::credential::tokens::CapabilityRequest {
            holder_ref: REF_B.to_owned(),
            session_ref: REF_C.to_owned(),
            context_ref: REF_D.to_owned(),
            resource_ref: REF_E.to_owned(),
            ability: String::from(molten_capability_authority_core::zero_trust::CONTAINMENT_POLICY_AUTHORITY_ABILITY),
            scope: String::from("host:node-alpha"),
            at_tick: now_secs,
            required_policy_refs: vec![REF_A.to_owned()],
            required_resource_refs: vec![REF_E.to_owned()],
            required_token_kind: Some(String::from("authority-token")),
            caveat_context: vec![String::from("hw-attested")],
        },
    };
    let digest = request.canonical_policy_update_digest_ref();
    let evidence = molten_capability_authority_core::zero_trust::UntrustedHardwareAttestationEvidence {
        root_kind: molten_capability_authority_core::zero_trust::HardwareAttestationRootKind::Tpm2UkiSiliconToCommit,
        cohort_ref: String::from("cohort-home"),
        request_digest_ref: digest.clone(),
        attestation_payload_bytes: b"tpm2-quote-payload".to_vec(),
        attested_at_secs: now_secs,
    };
    let hw_witness = molten_capability_authority_core::zero_trust::verify_hardware_attestation_evidence(
        &TestWiredHwAttestationVerifier,
        &evidence,
        &digest,
        now_secs,
    )
    .expect("hardware attestation witness");
    let (witness, _receipt) = molten_capability_authority_core::zero_trust::admit_auto_containment_policy_authority(
        &request,
        Some(&hw_witness),
        now_secs,
    )
    .expect("canonical containment policy authority witness");
    witness
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn host_ebpf_bridge_protects_all_7_rescue_entries_and_quarantines_spoofed_user_slice_unit() {
    let now_secs = 100;
    let stream = connected_ebpf_stream();
    let witness = mint_canonical_containment_witness(now_secs);
    let policy = admit_host_containment_policy_from_witness(&witness, true).expect("admit policy from witness");

    let mut bridge = HostEbpfContainmentBridge::new(TestQuarantinePort::default(), TestRevocationPort {
        calls: 0,
        propagation_ms: 14,
    });

    // ALL 7 compile-time PROTECTED_RESCUE_ALLOWLIST entries (including emergency.service,
    // rescue.service, and aspen-console-hardware-recovery.service) MUST be exempt!
    for entry in PROTECTED_RESCUE_ALLOWLIST {
        let unit_name = match entry.unit_match {
            molten_service_fsm_core::auto_containment::ProtectedUnitMatch::Exact(name) => name.to_owned(),
            molten_service_fsm_core::auto_containment::ProtectedUnitMatch::Prefix(prefix) => {
                format!("{prefix}0.service")
            }
        };
        let cgroup_path = if entry.cgroup_prefix.ends_with(".service") {
            entry.cgroup_prefix.to_owned()
        } else {
            format!("{}/{unit_name}", entry.cgroup_prefix)
        };
        let exec_path = format!(
            "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
            entry.rescue_id, entry.required_store_binary_suffix
        );
        let obs = EbpfContainmentObservation {
            window_ref: REF_C.to_owned(),
            window_status: EbpfObservationWindowStatus::Complete,
            observed_at_tick: now_secs,
            unit_name,
            cgroup_path,
            spoofable_comm: String::from("rescue"),
            executable_path: exec_path,
            expected_binary_digest_ref: Some(REF_D.to_owned()),
            observed_binary_digest_ref: Some(REF_D.to_owned()),
            is_anomaly_flagged: true,
            active_lease_refs: vec![String::from("rescue-cap")],
            active_session_refs: vec![String::from("rescue-sess")],
            active_stream_refs: vec![String::from("rescue-stream")],
            active_assertion_refs: vec![String::from("rescue-assert")],
        };
        let outcome = bridge
            .handle_observation(&stream, &policy, Some(&witness), &obs, now_secs)
            .expect("protected rescue evaluates");
        assert!(matches!(
            outcome,
            HostContainmentOutcome::ProtectedRescueExempt {
                rescue_id,
                quarantine_executed: false,
                ..
            } if rescue_id == entry.rescue_id
        ));
    }
    assert!(bridge.quarantine_port().quarantined.is_empty());
    assert_eq!(bridge.revocation_port().calls, 0);

    // Anti-spoofing negative: non-root `systemd-run --user --unit=serial-getty@x` under
    // `user.slice/...` MUST NOT be exempted and MUST be quarantined!
    let spoofed_user_unit = EbpfContainmentObservation {
        window_ref: REF_C.to_owned(),
        window_status: EbpfObservationWindowStatus::Complete,
        observed_at_tick: now_secs,
        unit_name: String::from("serial-getty@x.service"),
        cgroup_path: String::from("user.slice/user-1000.slice/serial-getty@x.service"),
        spoofable_comm: String::from("agetty"),
        executable_path: String::from("/dev/shm/dropper"),
        expected_binary_digest_ref: Some(REF_D.to_owned()),
        observed_binary_digest_ref: Some(REF_E.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("cap-spoof-1")],
        active_session_refs: vec![String::from("sess-1")],
        active_stream_refs: vec![String::from("stream-1")],
        active_assertion_refs: vec![String::from("assert-1")],
    };
    let spoof_outcome = bridge
        .handle_observation(&stream, &policy, Some(&witness), &spoofed_user_unit, now_secs)
        .expect("spoofed user.slice unit must quarantine");
    assert!(matches!(spoof_outcome, HostContainmentOutcome::QuarantinedAndReadyForReplayCapture(_)));
    assert_eq!(bridge.quarantine_port().quarantined, vec!["serial-getty@x.service"]);
    assert_eq!(bridge.revocation_port().calls, 1);

    // Quarantine port attempting BPF loader mutation denies fail-closed!
    let mut bad_bpf_bridge = HostEbpfContainmentBridge::new(
        TestQuarantinePort {
            quarantined: Vec::new(),
            mutate_bpf: true,
        },
        TestRevocationPort {
            calls: 0,
            propagation_ms: 10,
        },
    );
    assert_eq!(
        bad_bpf_bridge.handle_observation(&stream, &policy, Some(&witness), &spoofed_user_unit, now_secs),
        Err(HostContainmentError::BpfLoaderMutationForbidden)
    );
}
