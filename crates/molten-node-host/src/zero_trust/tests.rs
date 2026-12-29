//! Unit and live loopback `AF_UNIX` tests for host-side Zero-Trust & Continuity adapters.

use molten_core::fabric_observability::ClaimScope;
use molten_core::fabric_observability::EBPF_WINDOW_SCHEMA;
use molten_core::fabric_observability::EbpfAccounting;
use molten_core::fabric_observability::EbpfBinding;
use molten_core::fabric_observability::EbpfMapping;
use molten_core::fabric_observability::EbpfProfile;
use molten_core::fabric_observability::EbpfRecord;
use molten_core::fabric_observability::EbpfSignal;
use molten_core::fabric_observability::EbpfWindow;
use molten_core::fabric_observability::METRIC_DESCRIPTOR_SCHEMA;
use molten_core::fabric_observability::MetricAggregation;
use molten_core::fabric_observability::MetricDescriptor;
use molten_core::fabric_observability::MetricKind;
use molten_core::fabric_observability::OBSERVATION_PROFILE_SCHEMA;
use molten_core::fabric_observability::ObservationBounds;
use molten_core::fabric_observability::ObservationContext;
use molten_core::fabric_observability::ObservationProfile;
use molten_core::fabric_observability::REQUIRED_OBSERVABILITY_NON_CLAIMS;
use molten_core::fabric_transport::LOCAL_UNIX_PEERCRED_PROFILE;
use molten_core::fabric_transport::LocalListenerBindingKind;
use molten_core::fabric_transport::LocalPeerAdmissionPolicy;
use molten_core::fabric_transport::LocalPeerAuthMechanism;
use molten_core::fabric_transport::LocalPeerCapabilityBinding;
use molten_core::fabric_transport::LocalPeerCredIssue;
use molten_core::fabric_transport::LocalTransportEnforcementMode;
use molten_preserves_core::identity::ContentRef;
use molten_retention_core::continuity_holds::MantleCasBlobRef;

use super::*;
use crate::observability::EbpfFrameInput;
use crate::observability::EbpfStreamState;
use crate::observability::LinuxHostObservationStream;

const REF_A: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const REF_B: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const REF_C: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const REF_D: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const REF_E: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
const REF_F: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";

fn cref(raw: &str) -> ContentRef {
    ContentRef::parse(raw).expect("valid blake3 content ref")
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
            auth_mechanism: LocalPeerAuthMechanism::SoPeerCredAndPidfd,
            is_pidfd_verified: true,
        })
    }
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

    let policy = LocalPeerAdmissionPolicy {
        profile_id: LOCAL_UNIX_PEERCRED_PROFILE.to_owned(),
        allowed_uids: vec![self_uid],
        allowed_cgroup_prefixes: vec![cgroup.clone()],
        allowed_units: vec![unit.clone()],
        expected_socket_generation: 3,
        requires_pidfd_verification: true,
        enforcement_mode: LocalTransportEnforcementMode::Enforce,
    };

    // Negative: Loopback HTTP binding MUST deny fail-closed in Enforce mode before any bind.
    let sock_dir = std::env::temp_dir().join(format!("molten-host-unix-test-{pid}-{}", temp.open_dir(".").is_ok()));
    let _ = std::fs::create_dir_all(&sock_dir);
    let sock_path = sock_dir.join("control.sock");
    let _ = std::fs::remove_file(&sock_path);

    let loopback_err =
        LocalUnixPeerCredListener::bind(&sock_path, LocalListenerBindingKind::LoopbackHttpLegacy, policy.clone())
            .expect_err("loopback HTTP forbidden in Enforce");
    assert_eq!(loopback_err, LocalUnixHostError::Policy(LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce));

    // Positive: Real AF_UNIX bind + connect + SO_PEERCRED + verified pidfd port admits.
    let listener = LocalUnixPeerCredListener::bind(&sock_path, LocalListenerBindingKind::AfUnixPeerCred, policy)
        .expect("bind AF_UNIX listener");
    let client_path = sock_path.clone();
    let client_thread = std::thread::spawn(move || std::os::unix::net::UnixStream::connect(client_path));

    let capability = LocalPeerCapabilityBinding {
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

    // Negative: ProcfsPeerProvenanceInspector honestly reports SoPeerCredOnly -> denies fail-closed
    // when requires_pidfd_verification = true!
    let client_path2 = sock_path.clone();
    let client_thread2 = std::thread::spawn(move || std::os::unix::net::UnixStream::connect(client_path2));
    let pidfd_err = listener
        .accept_and_admit(3, &capability, &ProcfsPeerProvenanceInspector)
        .expect_err("SoPeerCredOnly must fail closed when pidfd is required");
    let _client_stream2 = client_thread2.join().expect("join client 2").expect("client connect 2");
    assert_eq!(pidfd_err, LocalUnixHostError::Policy(LocalPeerCredIssue::MissingPidfdVerification));

    // Negative: Stale socket generation denies fail-closed with exact StaleSocketGeneration.
    let client_path3 = sock_path.clone();
    let client_thread3 = std::thread::spawn(move || std::os::unix::net::UnixStream::connect(client_path3));
    let stale_err = listener
        .accept_and_admit(2, &capability, &VerifiedLiveProcfsPidfdPort)
        .expect_err("stale socket generation must deny");
    let _client_stream3 = client_thread3.join().expect("join client 3").expect("client connect 3");
    assert_eq!(stale_err, LocalUnixHostError::Policy(LocalPeerCredIssue::StaleSocketGeneration));

    let _ = std::fs::remove_dir_all(&sock_dir);
}

// ---------------------------------------------------------------------------
// 2. Continuity GC-root hold coordination tests (Continuity t7)
// ---------------------------------------------------------------------------

// r[verify molten.world_commit.continuity_snapshot_retention]
// r[verify molten.world_commit.mantle_cas_gc_root_coordination]
#[test]
fn host_gc_root_coordinator_pins_protects_and_enforces_authority_gated_release() {
    let dir = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("cap tempdir");
    let reopened = dir.open_dir(".").expect("open cap dir");
    let mut coord = HostContinuityGcRootCoordinator::with_cap_dir(reopened);

    let authority =
        VerifiedRetentionAuthorityWitness::verify(cref(REF_A), vec![cref(REF_B)], vec![cref(REF_C)], 500, 10)
            .expect("valid retention authority witness");

    let hold_input = HostSnapshotHoldInput {
        hold_name: String::from("workspace-continuity-snap-1"),
        commit_ref: cref(REF_D),
        prolly_root_ref: cref(REF_E),
        prolly_subtree_refs: vec![],
        mantle_blob_refs: vec![MantleCasBlobRef::parse(REF_F, None, 4096).expect("blob ref")],
        retention_class: String::from("replay-snapshot"),
        owner_ref: cref(REF_A),
        expires_at_tick: 1_000,
    };

    // Negative: Missing authority witness denies fail-closed.
    assert_eq!(coord.register_hold(None, &hold_input, 10), Err(HostGcHoldError::MissingAuthorityWitness));

    // Positive: Register hold persists manifest atomically and protects blobs from sweep.
    let reg = coord.register_hold(Some(&authority), &hold_input, 10).expect("register hold");
    assert!(dir.exists(CONTINUITY_GC_ROOT_MANIFEST_FILENAME));

    let sweep = coord.evaluate_sweep(&[cref(REF_D), cref(REF_F), cref(REF_B)]);
    assert_eq!(sweep.protected_refs, vec![cref(REF_D), cref(REF_F)]);
    assert_eq!(sweep.sweep_eligible_refs, vec![cref(REF_B)]);

    // Negative: Unauthorized release (missing witness) denies & keeps pin intact.
    let unauth_err = coord
        .release_hold(None, &hold_input.hold_name, reg.hold_ref.clone(), cref(REF_A), 20)
        .expect_err("unauthorized release must deny");
    assert!(matches!(
        unauth_err,
        HostGcHoldError::ReleaseDenied { ref reason, .. } if reason == "missing-retention-authority"
    ));
    assert!(coord.ledger().active_hold(&hold_input.hold_name).is_some());

    // Negative: Drifted/stale hold_ref denies & keeps pin intact.
    let stale_err = coord
        .release_hold(Some(&authority), &hold_input.hold_name, cref(REF_B), cref(REF_A), 25)
        .expect_err("stale hold ref must deny");
    assert!(matches!(
        stale_err,
        HostGcHoldError::ReleaseDenied { ref reason, .. } if reason == "stale-hold-ref"
    ));
    assert!(coord.ledger().active_hold(&hold_input.hold_name).is_some());

    // Positive: Authorized release with exact hold_ref succeeds and clears pin.
    let rel = coord
        .release_hold(Some(&authority), &hold_input.hold_name, reg.hold_ref, cref(REF_A), 30)
        .expect("authorized release succeeds");
    assert_eq!(rel.decision, "pass");
    assert!(coord.ledger().active_hold(&hold_input.hold_name).is_none());
}

// ---------------------------------------------------------------------------
// 3. Offline Break-Glass Local Recovery + Audit -> Enforce rollout tests (t7, t8)
// ---------------------------------------------------------------------------

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
// r[verify molten.authority.two_phase_audit_to_enforce_rollout]
#[test]
fn rollout_controller_requires_clean_soak_and_verified_offline_break_glass_drill() {
    let dir = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("cap tempdir");
    let mut bg_adapter = HostBreakGlassLocalAdapter::new("node-alpha", Some(dir.open_dir(".").expect("open dir")));
    assert!(!bg_adapter.requires_network());
    assert!(!bg_adapter.requires_raft_quorum());

    let mut controller = HostZeroTrustRolloutController::new_in_audit("node-alpha", 7).expect("init in audit");
    assert_eq!(controller.mode(), LocalTransportEnforcementMode::Audit);

    // Audit mode shadows legacy traffic without breaking it.
    let finding = controller
        .evaluate_legacy_surface(LegacySurfaceClass::LoopbackHttpListener, "legacy-ctl", false, 100)
        .expect("audit mode records shadow finding");
    assert_eq!(finding.surface, LegacySurfaceClass::LoopbackHttpListener);
    assert!(controller.check_local_listener_binding(LocalListenerBindingKind::LoopbackHttpLegacy).is_ok());

    // Negative: Drill claiming network or over-15m TTL denies fail-closed.
    let bad_net_receipt = HostBreakGlassDrillReceipt {
        node_id: String::from("node-alpha"),
        target_generation: 7,
        recovery_kind: HostBreakGlassRecoveryKind::OfflineTwoOfFourShares,
        requires_network: true,
        requires_raft_quorum: false,
        capability_ttl_secs: 600,
        is_delegable: false,
        completed_at_tick: 150,
        audit_receipt_ref: REF_A.to_owned(),
        capability_receipt_ref: REF_B.to_owned(),
    };
    assert_eq!(
        bg_adapter.verify_and_record_drill(&bad_net_receipt, 7),
        Err(HostBreakGlassError::NetworkDependencyForbidden)
    );

    let mut over_ttl_receipt = bad_net_receipt.clone();
    over_ttl_receipt.requires_network = false;
    over_ttl_receipt.capability_ttl_secs = 901;
    assert_eq!(
        bg_adapter.verify_and_record_drill(&over_ttl_receipt, 7),
        Err(HostBreakGlassError::OverTtlCeiling {
            requested_ttl_secs: 901,
            max_ttl_secs: 900,
        })
    );

    // Positive: Valid zero-network, zero-Raft break-glass drill succeeds and queues audit ref.
    let valid_drill = HostBreakGlassDrillReceipt {
        requires_network: false,
        capability_ttl_secs: 600,
        ..bad_net_receipt
    };
    let drill_witness = bg_adapter.verify_and_record_drill(&valid_drill, 7).expect("drill verifies");
    assert_eq!(bg_adapter.pending_reconciliation_refs(), &[REF_A.to_owned()]);
    assert!(dir.exists(HOST_BREAK_GLASS_PENDING_LOG));

    // Negative: Promoting without clean soak denies fail-closed, staying in Audit.
    assert_eq!(
        controller.promote_to_enforce(None, Some(&drill_witness)),
        Err(RolloutControllerError::MissingCleanSoakReceipt)
    );
    assert_eq!(controller.mode(), LocalTransportEnforcementMode::Audit);

    // Negative: Unmigrated critical callers without 2-of-4 waiver denies fail-closed.
    let dirty_soak_input = HostAuditSoakReceiptInput {
        node_id: String::from("node-alpha"),
        target_generation: 7,
        soak_started_tick: 100,
        soak_completed_tick: 200,
        unmigrated_critical_callers: 2,
        soak_evidence_ref: REF_C.to_owned(),
    };
    assert_eq!(
        VerifiedAuditSoakWitness::verify(&dirty_soak_input, None),
        Err(RolloutControllerError::UnmigratedCriticalCallersRemaining { count: 2 })
    );

    // Negative: 1-of-4 threshold quorum denies fail-closed.
    assert_eq!(
        VerifiedThresholdApprovalWitness::verify(&[ThresholdCustodyDomain::IphoneSecureEnclaveFaceId], 7, REF_D),
        Err(RolloutControllerError::InsufficientThresholdQuorum {
            distinct_domains: 1,
            required: 2,
        })
    );

    // Positive: Clean soak + valid break-glass drill promotes to Enforce!
    let clean_soak = VerifiedAuditSoakWitness::verify(
        &HostAuditSoakReceiptInput {
            unmigrated_critical_callers: 0,
            ..dirty_soak_input
        },
        None,
    )
    .expect("clean soak verifies");

    // Negative: Missing break-glass drill denies fail-closed.
    assert_eq!(
        controller.promote_to_enforce(Some(&clean_soak), None),
        Err(RolloutControllerError::MissingBreakGlassDrillReceipt)
    );

    let promo = controller
        .promote_to_enforce(Some(&clean_soak), Some(&drill_witness))
        .expect("promote to Enforce succeeds");
    assert_eq!(promo.active_mode, LocalTransportEnforcementMode::Enforce);
    assert!(promo.legacy_loopback_http_disabled);
    assert!(promo.standing_credentials_disabled);
    assert!(promo.classical_and_unpkg_disabled);

    // Enforce disables legacy loopback HTTP, standing credentials, and classical/.unpkg!
    assert_eq!(
        controller.check_local_listener_binding(LocalListenerBindingKind::LoopbackHttpLegacy),
        Err(RolloutControllerError::LocalListenerDenied(LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce))
    );
    assert_eq!(
        controller.evaluate_legacy_surface(LegacySurfaceClass::StandingCredential, "old-svc", true, 250),
        Err(RolloutControllerError::LegacySurfaceForbiddenInEnforce(LegacySurfaceClass::StandingCredential))
    );

    // Negative: Unauthorized rollback denies fail-closed.
    assert_eq!(controller.rollback_to_audit(None), Err(RolloutControllerError::MissingRollbackAuthorization));

    // Positive: 2-of-4 threshold approval rolls back Enforce -> Audit cleanly.
    let quorum = VerifiedThresholdApprovalWitness::verify(
        &[
            ThresholdCustodyDomain::IphoneSecureEnclaveFaceId,
            ThresholdCustodyDomain::PhysicalFido2YubiKey,
        ],
        7,
        REF_E,
    )
    .expect("2-of-4 quorum verifies");
    let rb = controller
        .rollback_to_audit(Some(RollbackAuthorization::ThresholdQuorum(&quorum)))
        .expect("threshold rollback succeeds");
    assert_eq!(rb.active_mode, LocalTransportEnforcementMode::Audit);
    assert_eq!(controller.mode(), LocalTransportEnforcementMode::Audit);
}

// ---------------------------------------------------------------------------
// 4. Continuous read-only eBPF -> quarantine -> forensic request bridge (t11/t12)
// ---------------------------------------------------------------------------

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
        plan_ref: &str,
        _unit_name: &str,
        capability_ids: &[String],
        stream_refs: &[String],
        assertion_refs: &[String],
    ) -> Result<HostContainmentRevocationReceipt, HostContainmentError> {
        self.calls = self.calls.saturating_add(1);
        Ok(HostContainmentRevocationReceipt {
            plan_ref: plan_ref.to_owned(),
            revoked_capability_count: capability_ids.len() as u64,
            fenced_stream_count: stream_refs.len() as u64,
            retracted_assertion_count: assertion_refs.len() as u64,
            observed_propagation_ms: self.propagation_ms,
            revocation_receipt_ref: REF_F.to_owned(),
        })
    }
}

fn b3_seed(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

fn connected_ebpf_stream() -> LinuxHostObservationStream {
    let obs = ObservationProfile {
        schema: String::from(OBSERVATION_PROFILE_SCHEMA),
        profile_id: String::from("ebpf-live"),
        profile_ref: b3_seed(1),
        bounds: ObservationBounds {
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
        non_claims: REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    };
    let binding = EbpfBinding {
        machine: String::from("aspen1"),
        generation: String::from("gen-1"),
        pack: format!("onix:blake3:bpf-pack:{:064x}", 20),
        program: b3_seed(21),
        object: b3_seed(22),
        kernel: format!("onix:blake3:kernel-build:{:064x}", 23),
        btf: b3_seed(24),
        schema: String::from(EBPF_WINDOW_SCHEMA),
        scope: b3_seed(3),
        accounting: b3_seed(26),
        adapter: b3_seed(27),
    };
    let ebpf_profile = EbpfProfile {
        binding: binding.clone(),
        mappings: vec![EbpfMapping {
            signal: EbpfSignal::Process,
            descriptor: MetricDescriptor {
                schema: String::from(METRIC_DESCRIPTOR_SCHEMA),
                descriptor_id: String::from("proc-0"),
                descriptor_ref: b3_seed(10),
                profile_ref: b3_seed(1),
                name: String::from("host_process_events"),
                unit: String::from("count"),
                kind: MetricKind::Counter,
                aggregation: MetricAggregation::Sum,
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
    let mut stream = LinuxHostObservationStream::new(obs, ebpf_profile, 16, 16);
    let window = EbpfWindow {
        schema: String::from(EBPF_WINDOW_SCHEMA),
        binding,
        generation: 1,
        start: 0,
        end: 10,
        records: vec![EbpfRecord {
            stream: 0,
            sequence: 0,
            tick: 5,
            signal: EbpfSignal::Process,
            value: 1,
        }],
        encoded_bytes: 128,
        accounting: Some(EbpfAccounting {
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
    let outcome = stream.ingest(EbpfFrameInput::Window {
        window: Box::new(window),
        context: ObservationContext {
            source_id: String::from("ebpf-live"),
            source_ref: b3_seed(2),
            profile_ref: b3_seed(1),
            scope: ClaimScope::LocalComponent,
            generation: 1,
            observed_tick: 10,
            valid_until_tick: 15,
            resource_ref: b3_seed(3),
            evidence_refs: vec![b3_seed(4)],
            non_claims: REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
        },
        now_tick: 10,
    });
    assert!(matches!(outcome, crate::observability::EbpfIngestOutcome::Projected {
        state: EbpfStreamState::Connected { generation: 1 },
        ..
    }));
    stream
}

fn sample_host_containment_policy() -> AdmittedHostContainmentPolicy {
    let pins = HOST_PROTECTED_RESCUE_ALLOWLIST
        .iter()
        .map(|entry| HostPinnedRescueBinary {
            rescue_id: entry.rescue_id.to_owned(),
            immutable_store_path: format!(
                "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                entry.rescue_id, entry.required_store_binary_suffix
            ),
            binary_digest_ref: REF_D.to_owned(),
        })
        .collect();
    AdmittedHostContainmentPolicy::admit(&HostAutoContainmentPolicyInput {
        policy_ref: REF_A.to_owned(),
        policy_authority_ref: REF_B.to_owned(),
        is_enabled: true,
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: Vec::new(),
        pinned_rescue_binaries: pins,
        allow_mantle_store_prefix: true,
        revocation_slo_ms: 100,
    })
    .expect("valid host containment policy admits")
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn host_ebpf_bridge_quarantines_non_store_execve_and_unconditionally_exempts_protected_rescue() {
    let stream = connected_ebpf_stream();
    let policy = sample_host_containment_policy();
    let auth = VerifiedContainmentAuthorityWitness::verify(REF_B, true, true, 1, 500, 100)
        .expect("valid containment authority witness");

    let mut bridge = HostEbpfContainmentBridge::new(TestQuarantinePort::default(), TestRevocationPort {
        calls: 0,
        propagation_ms: 14,
    });

    // Protected rescue unit MUST NEVER be quarantined or revoked.
    let rescue_event = HostEbpfContainmentEvent {
        window_ref: REF_C.to_owned(),
        is_window_complete: true,
        observed_at_tick: 100,
        unit_name: String::from("onixos-rescue-iroh.service"),
        cgroup_path: String::from("system.slice/onixos-rescue-iroh.service"),
        executable_path: String::from(
            "/nix/store/0123456789abcdef0123456789abcdef-onixos-rescue-iroh/bin/onixos-rescue-iroh",
        ),
        spoofable_comm: String::from("onixos-rescue-iroh"),
        expected_binary_digest_ref: Some(REF_D.to_owned()),
        observed_binary_digest_ref: Some(REF_D.to_owned()),
        active_capability_ids: vec![String::from("rescue-cap")],
        active_stream_refs: vec![String::from("rescue-stream")],
        active_assertion_refs: vec![String::from("rescue-assert")],
    };
    let rescue_outcome = bridge
        .handle_observation(&stream, &policy, Some(&auth), &rescue_event, 100)
        .expect("protected rescue evaluates");
    assert!(matches!(rescue_outcome, HostContainmentOutcome::ProtectedRescueExempt {
        rescue_id: "onixos-rescue-iroh",
        quarantine_executed: false,
        ..
    }));
    assert!(bridge.quarantine_port().quarantined.is_empty());
    assert_eq!(bridge.revocation_port().calls, 0);

    // Non-store execve from a non-protected unit -> quarantine + revocation + redacted forensic req.
    let attack_event = HostEbpfContainmentEvent {
        window_ref: REF_C.to_owned(),
        is_window_complete: true,
        observed_at_tick: 105,
        unit_name: String::from("worker-rogue.service"),
        cgroup_path: String::from("system.slice/worker-rogue.service"),
        executable_path: String::from("/dev/shm/dropper --token=LEAK_FORBIDDEN"),
        spoofable_comm: String::from("onixos-rescue-iroh"),
        expected_binary_digest_ref: Some(REF_D.to_owned()),
        observed_binary_digest_ref: Some(REF_E.to_owned()),
        active_capability_ids: vec![String::from("cap-1")],
        active_stream_refs: vec![String::from("stream-1")],
        active_assertion_refs: vec![String::from("assert-1")],
    };
    let attack_outcome = bridge
        .handle_observation(&stream, &policy, Some(&auth), &attack_event, 105)
        .expect("attack triggers containment");
    match attack_outcome {
        HostContainmentOutcome::QuarantinedAndReadyForReplayCapture(report) => {
            let forensic_request = report.forensic_request;
            assert_eq!(forensic_request.redacted_unit_name, "worker-rogue.service");
            assert_eq!(forensic_request.trigger_kind, HostEbpfTriggerKind::TamperedBinaryDigest);
            assert!(!forensic_request.mutated_bpf_loader_state);
            assert!(!format!("{forensic_request:?}").contains("LEAK_FORBIDDEN"));
        }
        other => panic!("expected QuarantinedAndReadyForReplayCapture, got {other:?}"),
    }
    assert_eq!(bridge.quarantine_port().quarantined, vec!["worker-rogue.service"]);
    assert_eq!(bridge.revocation_port().calls, 1);

    // Negative: Quarantine port claiming BPF loader mutation denies fail-closed!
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
        bad_bpf_bridge.handle_observation(&stream, &policy, Some(&auth), &attack_event, 105),
        Err(HostContainmentError::BpfLoaderMutationForbidden)
    );

    // Negative: Adversarial policy reload removing protected rescue denies fail-closed!
    let bad_policy = AdmittedHostContainmentPolicy::admit(&HostAutoContainmentPolicyInput {
        policy_ref: REF_A.to_owned(),
        policy_authority_ref: REF_B.to_owned(),
        is_enabled: true,
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: vec![String::from("onixos-rescue-iroh")],
        pinned_rescue_binaries: policy.pinned_rescue_binaries().to_vec(),
        allow_mantle_store_prefix: true,
        revocation_slo_ms: 100,
    });
    assert_eq!(bad_policy, Err(HostContainmentError::ProtectedRescueInvariantViolation));
}
