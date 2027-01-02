//! Planted cross-family, placement, rail/patchbay, loopback/binding, Lattice promotion-barrier,
//! and actor-failover negative controls (Controls 3, 4, 8, 9, 10, 11).

type RowId = crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId;
type RowPayload = crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload;
type RowArtifact = crate::testbed::dynamic_evidence::family_model::FamilyEvidenceArtifact;
type Issue = crate::testbed::dynamic_evidence::issue::DynamicIssue;
type Decl = crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration;
type Files = std::collections::BTreeMap<String, Vec<u8>>;
type LatticeInput = crate::testbed::dynamic_evidence::preflight::LatticePromotionGateInput;
type LatticeStage = crate::testbed::dynamic_evidence::preflight::LatticeStageOutcome;

fn build_artifact(family: RowId, decl: &Decl, binding: &str) -> (RowArtifact, Files) {
    super::samples::build_family_artifact(family, decl, binding)
}

fn verify_row(
    family: RowId,
    artifact: &RowArtifact,
    ctx: (&Decl, &str),
    files: &Files,
) -> Result<crate::testbed::dynamic_evidence::producers::VerifiedFamilyRow, Issue> {
    let mut rdr = super::fixtures::reader_for(files);
    crate::testbed::dynamic_evidence::producers::verify_family_evidence(family, artifact, ctx.0, ctx.1, &mut rdr)
}

// Control (3): Valid Raft bundle offered for unrelated capability rows -> DENIED.
// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn control_03_valid_raft_bundle_offered_for_unrelated_capability_row_is_denied() {
    let decl = super::fixtures::multi_host_declaration();
    let binding = super::fixtures::binding_ref();
    let (raft_artifact, raft_files) = build_artifact(RowId::QuorumLossAndRecoveryCrossHost, &decl, &binding);
    let raft_json = serde_json::to_value(&raft_artifact).expect("raft json");
    let raw_bundle_json = match &raft_artifact.payload {
        RowPayload::ControlPlaneRaftDynamic { dynamic_bundle } => {
            serde_json::to_value(dynamic_bundle).expect("raw bundle json")
        }
        _ => panic!("expected raft payload"),
    };
    let verify_json = crate::testbed::dynamic_evidence::producers::verify_family_evidence_json;
    for unrelated in [
        RowId::DurableRestartCrossHost,
        RowId::RemoteFrameCrossHost,
        RowId::PostEffectUncertaintyCrossHost,
    ] {
        assert_eq!(
            verify_row(unrelated, &raft_artifact, (&decl, &binding), &raft_files),
            Err(Issue::CrossFamilySubstitutionDenied)
        );
        let mut rdr2 = super::fixtures::reader_for(&raft_files);
        assert_eq!(
            verify_json(unrelated, &raw_bundle_json, &decl, &binding, &mut rdr2),
            Err(Issue::CrossFamilySubstitutionDenied)
        );
        let mut rdr3 = super::fixtures::reader_for(&raft_files);
        assert_eq!(
            verify_json(unrelated, &raft_json, &decl, &binding, &mut rdr3),
            Err(Issue::CrossFamilySubstitutionDenied)
        );
    }
}

// Control (4): Two distinct endpoints on one physical host (or guest-sig-only) -> DENIED for
// *-cross-host. r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn control_04_same_physical_host_or_guest_sig_only_denied_for_cross_host() {
    let decl = super::fixtures::multi_host_declaration();
    let binding = super::fixtures::binding_ref();
    let (mut artifact, files) = build_artifact(RowId::RemoteFrameCrossHost, &decl, &binding);

    artifact.placement_readback = None;
    assert_eq!(
        verify_row(RowId::RemoteFrameCrossHost, &artifact, (&decl, &binding), &files),
        Err(Issue::PlacementReadbackMissing)
    );

    let mut guest_only = super::fixtures::same_host_placement(&decl);
    guest_only.mode = "guest-endpoint-signature-only".into();
    artifact.placement_readback = Some(guest_only);
    assert_eq!(
        verify_row(RowId::RemoteFrameCrossHost, &artifact, (&decl, &binding), &files),
        Err(Issue::PlacementGuestSigOnly)
    );

    artifact.placement_readback = Some(super::fixtures::same_host_placement(&decl));
    assert_eq!(
        verify_row(RowId::RemoteFrameCrossHost, &artifact, (&decl, &binding), &files),
        Err(Issue::PlacementSamePhysicalHost)
    );

    let (input, mut run_files) = super::samples::build_dynamic_run(&decl, super::samples::RunRequest {
        class: "dynamic-partition-recovery",
        run_id: "run-same-host",
        run_kind: crate::testbed::dynamic_evidence::classes::DynamicRunKind::Partition,
        binding: &binding,
    });
    run_files.insert(
        format!("run-same-host/{}", crate::testbed::dynamic_evidence::content::PLACEMENT_FILE),
        serde_json::to_vec(&super::fixtures::same_host_placement(&decl)).expect("placement json"),
    );
    let mut rdr = super::fixtures::reader_for(&run_files);
    assert_eq!(
        crate::testbed::dynamic_evidence::bundle::assemble_dynamic_bundle(&input, &decl, &mut rdr),
        Err(Issue::PlacementSamePhysicalHost)
    );
}

// Control (8): Bare-metal, patchbay, or nixos-vm-for-cross-host -> DENIED.
// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn control_08_bare_metal_patchbay_and_vm_for_cross_host_are_denied() {
    let vm_decl = super::fixtures::nixos_vm_declaration();
    let lan_decl = super::fixtures::multi_host_declaration();
    let binding = super::fixtures::binding_ref();

    let (mut bare_metal, files) = build_artifact(RowId::DurableRestartNixosVm, &vm_decl, &binding);
    bare_metal.header.execution_rail = "bare-metal".into();
    assert_eq!(
        verify_row(RowId::DurableRestartNixosVm, &bare_metal, (&vm_decl, &binding), &files),
        Err(Issue::BareMetalForVmDenied)
    );

    let (mut patchbay_vm, files) = build_artifact(RowId::FrameAndFencingNixosVm, &vm_decl, &binding);
    patchbay_vm.header.network_backend = "patchbay".into();
    assert_eq!(
        verify_row(RowId::FrameAndFencingNixosVm, &patchbay_vm, (&vm_decl, &binding), &files),
        Err(Issue::SimulatedBackendDenied)
    );

    let (mut patchbay_lan, files) = build_artifact(RowId::RemoteFrameCrossHost, &lan_decl, &binding);
    patchbay_lan.header.network_backend = "patchbay-0.7.0".into();
    assert_eq!(
        verify_row(RowId::RemoteFrameCrossHost, &patchbay_lan, (&lan_decl, &binding), &files),
        Err(Issue::SimulatedBackendDenied)
    );

    let (mut vm_for_cross, files) = build_artifact(RowId::RemoteFrameCrossHost, &lan_decl, &binding);
    vm_for_cross.header.declaration_ref = vm_decl.declaration_ref.clone();
    assert_eq!(
        verify_row(RowId::RemoteFrameCrossHost, &vm_for_cross, (&vm_decl, &binding), &files),
        Err(Issue::VmForCrossHostDenied)
    );
}

// Control (9): Loopback path or mismatched binding_ref -> DENIED.
// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn control_09_loopback_path_or_mismatched_binding_ref_is_denied() {
    let decl = super::fixtures::multi_host_declaration();
    let binding = super::fixtures::binding_ref();
    let other_binding = super::fixtures::ref_of("mismatched-startup-binding");

    let (mut loopback_art, files) = build_artifact(RowId::RemoteFrameCrossHost, &decl, &binding);
    loopback_art.header.network_backend = "loopback".into();
    assert_eq!(
        verify_row(RowId::RemoteFrameCrossHost, &loopback_art, (&decl, &binding), &files),
        Err(Issue::LoopbackPathDenied)
    );

    let (mut loopback_ep, files) = build_artifact(RowId::RemoteFrameCrossHost, &decl, &binding);
    if let RowPayload::TransportFrameAndFencing {
        ref mut sender_endpoint,
        ..
    } = loopback_ep.payload
    {
        *sender_endpoint = "127.0.0.1:7500".into();
    }
    assert_eq!(
        verify_row(RowId::RemoteFrameCrossHost, &loopback_ep, (&decl, &binding), &files),
        Err(Issue::LoopbackPathDenied)
    );

    let (valid_art, files) = build_artifact(RowId::DurableRestartCrossHost, &decl, &binding);
    assert_eq!(
        verify_row(RowId::DurableRestartCrossHost, &valid_art, (&decl, &other_binding), &files),
        Err(Issue::BindingRef)
    );
    let (input, run_files) = super::samples::build_dynamic_run(&decl, super::samples::RunRequest {
        class: "dynamic-partition-recovery",
        run_id: "run-bind",
        run_kind: crate::testbed::dynamic_evidence::classes::DynamicRunKind::Partition,
        binding: &binding,
    });
    let mut rdr = super::fixtures::reader_for(&run_files);
    let mut bundle = crate::testbed::dynamic_evidence::bundle::assemble_dynamic_bundle(&input, &decl, &mut rdr)
        .expect("assemble")
        .bundle;
    bundle.binding_ref = other_binding;
    let mut rdr = super::fixtures::reader_for(&run_files);
    assert_eq!(
        crate::testbed::dynamic_evidence::bundle::verify_dynamic_evidence_bundle(&bundle, &decl, &mut rdr),
        Err(Issue::SummaryBinding)
    );
}

// Control (10): Lattice failed stage, soak gap, or cassette replay halts promotion & retains
// diagnostics. r[verify molten.testing_harness.lattice_golden_multihost_workflow]
#[test]
fn control_10_lattice_failed_stage_soak_gap_and_cassette_replay_halt_promotion() {
    let eval_gate = crate::testbed::dynamic_evidence::preflight::evaluate_lattice_promotion_gate;
    let raw_diag = vec![
        super::fixtures::ref_of("raw-stage-stderr"),
        super::fixtures::ref_of("raw-raft-wal-trace"),
    ];
    let ok_stage = LatticeStage {
        stage_id: "raft-dynamic".into(),
        passed: true,
        diagnostic_ref: super::fixtures::ref_of("ok"),
    };
    let failed_stage = LatticeInput {
        stages: vec![ok_stage.clone(), LatticeStage {
            stage_id: "disk-loss".into(),
            passed: false,
            diagnostic_ref: super::fixtures::ref_of("fail"),
        }],
        observed_soak_gap_ms: 100,
        max_soak_gap_ms: 1_000,
        provenance_mode: "fresh-execution".into(),
        retained_raw_diagnostics: raw_diag.clone(),
    };
    let (issue, verdict) = eval_gate(&failed_stage).expect_err("must halt promotion");
    assert_eq!(issue, Issue::SoakGapOrFailure);
    assert!(!verdict.promoted);
    assert_eq!(verdict.retained_raw_diagnostics, raw_diag);

    let soak_gap = LatticeInput {
        stages: vec![ok_stage.clone()],
        observed_soak_gap_ms: 2_500,
        max_soak_gap_ms: 1_000,
        provenance_mode: "fresh-execution".into(),
        retained_raw_diagnostics: raw_diag.clone(),
    };
    let (issue, verdict) = eval_gate(&soak_gap).expect_err("soak gap halts promotion");
    assert_eq!(issue, Issue::SoakGapOrFailure);
    assert!(!verdict.promoted);
    assert_eq!(verdict.retained_raw_diagnostics, raw_diag);

    let cassette = LatticeInput {
        stages: vec![ok_stage],
        observed_soak_gap_ms: 50,
        max_soak_gap_ms: 1_000,
        provenance_mode: "cassette-replay".into(),
        retained_raw_diagnostics: raw_diag,
    };
    let (issue, verdict) = eval_gate(&cassette).expect_err("cassette cannot promote");
    assert_eq!(issue, Issue::CassetteReplayDenied);
    assert!(!verdict.promoted);
}

// Control (11): Zero-progress actor run, stale-incarnation write, and unauthorized dial -> DENIED.
// r[verify molten.addressable_actor.cross_host_wasm_failover_proof]
#[test]
fn control_11_zero_progress_stale_incarnation_and_unauthorized_dial_are_denied() {
    let judge = crate::testbed::dynamic_evidence::preflight::judge_actor_failover;
    let base = crate::testbed::dynamic_evidence::preflight::ActorFailoverRun {
        caller_host: "britton-desktop".into(),
        initial_owner: "aspen1".into(),
        failover_owner: "aspen3".into(),
        returned_owner: "aspen1".into(),
        committed_before_failover: 10,
        committed_during_failover: 10,
        committed_after_return: 10,
        duplicate_committed_effects: 0,
        stale_incarnation_commits_accepted: 0,
        unauthorized_dials_accepted: 0,
        uncertain_classified_honestly: true,
        replay_complete_offline_verified: true,
    };
    let mut zero_progress = base.clone();
    zero_progress.committed_during_failover = 0;
    assert_eq!(judge(&zero_progress), Err(Issue::ZeroProgressActorDenied));

    let mut stale_write = base.clone();
    stale_write.stale_incarnation_commits_accepted = 1;
    assert_eq!(judge(&stale_write), Err(Issue::StaleIncarnationDenied));

    let mut unauthorized_dial = base;
    unauthorized_dial.unauthorized_dials_accepted = 1;
    assert_eq!(judge(&unauthorized_dial), Err(Issue::UnauthorizedDialDenied));
}
