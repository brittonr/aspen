//! Planted cross-family, placement, rail/patchbay, loopback/binding, Lattice promotion-barrier,
//! and actor-failover negative controls (Controls 3, 4, 8, 9, 10, 11).

use super::fixtures::binding_ref;
use super::fixtures::multi_host_declaration;
use super::fixtures::nixos_vm_declaration;
use super::fixtures::reader_for;
use super::fixtures::ref_of;
use super::fixtures::same_host_placement;
use super::run_fixtures::build_dynamic_run;
use super::run_fixtures::build_family_artifact;
use crate::testbed::dynamic_evidence::bundle::assemble_dynamic_bundle;
use crate::testbed::dynamic_evidence::bundle::verify_dynamic_evidence_bundle;
use crate::testbed::dynamic_evidence::classes::DynamicRunKind;
use crate::testbed::dynamic_evidence::content::PLACEMENT_FILE;
use crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId;
use crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload;
use crate::testbed::dynamic_evidence::issue::DynamicIssue;
use crate::testbed::dynamic_evidence::preflight::ActorFailoverRun;
use crate::testbed::dynamic_evidence::preflight::LatticePromotionGateInput;
use crate::testbed::dynamic_evidence::preflight::LatticeStageOutcome;
use crate::testbed::dynamic_evidence::preflight::evaluate_lattice_promotion_gate;
use crate::testbed::dynamic_evidence::preflight::judge_actor_failover;
use crate::testbed::dynamic_evidence::producers::verify_family_evidence;
use crate::testbed::dynamic_evidence::producers::verify_family_evidence_json;

// Control (3): Valid Raft bundle offered for unrelated capability rows -> DENIED.
// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn control_03_valid_raft_bundle_offered_for_unrelated_capability_row_is_denied() {
    let decl = multi_host_declaration();
    let binding = binding_ref();
    let (raft_artifact, raft_files) =
        build_family_artifact(CapabilityFamilyId::QuorumLossAndRecoveryCrossHost, &decl, &binding);
    let raft_json = serde_json::to_value(&raft_artifact).expect("raft json");
    let raw_bundle_json = match &raft_artifact.payload {
        FamilyEvidencePayload::ControlPlaneRaftDynamic { dynamic_bundle } => {
            serde_json::to_value(dynamic_bundle).expect("raw bundle json")
        }
        _ => panic!("expected raft payload"),
    };
    for unrelated in [
        CapabilityFamilyId::DurableRestartCrossHost,
        CapabilityFamilyId::RemoteFrameCrossHost,
        CapabilityFamilyId::PostEffectUncertaintyCrossHost,
    ] {
        let mut rdr1 = reader_for(&raft_files);
        assert_eq!(
            verify_family_evidence(unrelated, &raft_artifact, &decl, &binding, &mut rdr1),
            Err(DynamicIssue::CrossFamilySubstitutionDenied)
        );
        let mut rdr2 = reader_for(&raft_files);
        assert_eq!(
            verify_family_evidence_json(unrelated, &raw_bundle_json, &decl, &binding, &mut rdr2),
            Err(DynamicIssue::CrossFamilySubstitutionDenied)
        );
        let mut rdr3 = reader_for(&raft_files);
        assert_eq!(
            verify_family_evidence_json(unrelated, &raft_json, &decl, &binding, &mut rdr3),
            Err(DynamicIssue::CrossFamilySubstitutionDenied)
        );
    }
}

// Control (4): Two distinct endpoints on one physical host (or guest-sig-only) -> DENIED for
// *-cross-host. r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn control_04_same_physical_host_or_guest_sig_only_denied_for_cross_host() {
    let decl = multi_host_declaration();
    let binding = binding_ref();
    let (mut artifact, files) = build_family_artifact(CapabilityFamilyId::RemoteFrameCrossHost, &decl, &binding);

    artifact.placement_readback = None;
    let mut rdr = reader_for(&files);
    assert_eq!(
        verify_family_evidence(CapabilityFamilyId::RemoteFrameCrossHost, &artifact, &decl, &binding, &mut rdr),
        Err(DynamicIssue::PlacementReadbackMissing)
    );

    let mut guest_only = same_host_placement(&decl);
    guest_only.mode = "guest-endpoint-signature-only".into();
    artifact.placement_readback = Some(guest_only);
    let mut rdr = reader_for(&files);
    assert_eq!(
        verify_family_evidence(CapabilityFamilyId::RemoteFrameCrossHost, &artifact, &decl, &binding, &mut rdr),
        Err(DynamicIssue::PlacementGuestSigOnly)
    );

    artifact.placement_readback = Some(same_host_placement(&decl));
    let mut rdr = reader_for(&files);
    assert_eq!(
        verify_family_evidence(CapabilityFamilyId::RemoteFrameCrossHost, &artifact, &decl, &binding, &mut rdr),
        Err(DynamicIssue::PlacementSamePhysicalHost)
    );

    let (input, mut run_files) =
        build_dynamic_run(&decl, "dynamic-partition-recovery", "run-same-host", DynamicRunKind::Partition, &binding);
    run_files.insert(
        format!("run-same-host/{PLACEMENT_FILE}"),
        serde_json::to_vec(&same_host_placement(&decl)).expect("placement json"),
    );
    let mut rdr = reader_for(&run_files);
    assert_eq!(assemble_dynamic_bundle(&input, &decl, &mut rdr), Err(DynamicIssue::PlacementSamePhysicalHost));
}

// Control (8): Bare-metal, patchbay, or nixos-vm-for-cross-host -> DENIED.
// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn control_08_bare_metal_patchbay_and_vm_for_cross_host_are_denied() {
    let vm_decl = nixos_vm_declaration();
    let lan_decl = multi_host_declaration();
    let binding = binding_ref();

    let (mut bare_metal, files) = build_family_artifact(CapabilityFamilyId::DurableRestartNixosVm, &vm_decl, &binding);
    bare_metal.header.execution_rail = "bare-metal".into();
    let mut rdr = reader_for(&files);
    assert_eq!(
        verify_family_evidence(CapabilityFamilyId::DurableRestartNixosVm, &bare_metal, &vm_decl, &binding, &mut rdr),
        Err(DynamicIssue::BareMetalForVmDenied)
    );

    let (mut patchbay_vm, files) =
        build_family_artifact(CapabilityFamilyId::FrameAndFencingNixosVm, &vm_decl, &binding);
    patchbay_vm.header.network_backend = "patchbay".into();
    let mut rdr = reader_for(&files);
    assert_eq!(
        verify_family_evidence(CapabilityFamilyId::FrameAndFencingNixosVm, &patchbay_vm, &vm_decl, &binding, &mut rdr),
        Err(DynamicIssue::SimulatedBackendDenied)
    );

    let (mut patchbay_lan, files) =
        build_family_artifact(CapabilityFamilyId::RemoteFrameCrossHost, &lan_decl, &binding);
    patchbay_lan.header.network_backend = "patchbay-0.7.0".into();
    let mut rdr = reader_for(&files);
    assert_eq!(
        verify_family_evidence(CapabilityFamilyId::RemoteFrameCrossHost, &patchbay_lan, &lan_decl, &binding, &mut rdr),
        Err(DynamicIssue::SimulatedBackendDenied)
    );

    let (mut vm_for_cross, files) =
        build_family_artifact(CapabilityFamilyId::RemoteFrameCrossHost, &lan_decl, &binding);
    vm_for_cross.header.declaration_ref = vm_decl.declaration_ref.clone();
    let mut rdr = reader_for(&files);
    assert_eq!(
        verify_family_evidence(CapabilityFamilyId::RemoteFrameCrossHost, &vm_for_cross, &vm_decl, &binding, &mut rdr),
        Err(DynamicIssue::VmForCrossHostDenied)
    );
}

// Control (9): Loopback path or mismatched binding_ref -> DENIED.
// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn control_09_loopback_path_or_mismatched_binding_ref_is_denied() {
    let decl = multi_host_declaration();
    let binding = binding_ref();
    let other_binding = ref_of("mismatched-startup-binding");

    let (mut loopback_art, files) = build_family_artifact(CapabilityFamilyId::RemoteFrameCrossHost, &decl, &binding);
    loopback_art.header.network_backend = "loopback".into();
    let mut rdr = reader_for(&files);
    assert_eq!(
        verify_family_evidence(CapabilityFamilyId::RemoteFrameCrossHost, &loopback_art, &decl, &binding, &mut rdr),
        Err(DynamicIssue::LoopbackPathDenied)
    );

    let (mut loopback_ep, files) = build_family_artifact(CapabilityFamilyId::RemoteFrameCrossHost, &decl, &binding);
    if let FamilyEvidencePayload::TransportFrameAndFencing {
        ref mut sender_endpoint,
        ..
    } = loopback_ep.payload
    {
        *sender_endpoint = "127.0.0.1:7500".into();
    }
    let mut rdr = reader_for(&files);
    assert_eq!(
        verify_family_evidence(CapabilityFamilyId::RemoteFrameCrossHost, &loopback_ep, &decl, &binding, &mut rdr),
        Err(DynamicIssue::LoopbackPathDenied)
    );

    let (valid_art, files) = build_family_artifact(CapabilityFamilyId::DurableRestartCrossHost, &decl, &binding);
    let mut rdr = reader_for(&files);
    assert_eq!(
        verify_family_evidence(
            CapabilityFamilyId::DurableRestartCrossHost,
            &valid_art,
            &decl,
            &other_binding,
            &mut rdr
        ),
        Err(DynamicIssue::BindingRef)
    );
    let (input, run_files) =
        build_dynamic_run(&decl, "dynamic-partition-recovery", "run-bind", DynamicRunKind::Partition, &binding);
    let mut rdr = reader_for(&run_files);
    let mut bundle = assemble_dynamic_bundle(&input, &decl, &mut rdr).expect("assemble").bundle;
    bundle.binding_ref = other_binding;
    let mut rdr = reader_for(&run_files);
    assert_eq!(verify_dynamic_evidence_bundle(&bundle, &decl, &mut rdr), Err(DynamicIssue::SummaryBinding));
}

// Control (10): Lattice failed stage, soak gap, or cassette replay halts promotion & retains
// diagnostics. r[verify molten.testing_harness.lattice_golden_multihost_workflow]
#[test]
fn control_10_lattice_failed_stage_soak_gap_and_cassette_replay_halt_promotion() {
    let raw_diag = vec![ref_of("raw-stage-stderr"), ref_of("raw-raft-wal-trace")];
    let failed_stage = LatticePromotionGateInput {
        stages: vec![
            LatticeStageOutcome {
                stage_id: "raft-dynamic".into(),
                passed: true,
                diagnostic_ref: ref_of("ok"),
            },
            LatticeStageOutcome {
                stage_id: "disk-loss".into(),
                passed: false,
                diagnostic_ref: ref_of("fail"),
            },
        ],
        observed_soak_gap_ms: 100,
        max_soak_gap_ms: 1_000,
        provenance_mode: "fresh-execution".into(),
        retained_raw_diagnostics: raw_diag.clone(),
    };
    let (issue, verdict) = evaluate_lattice_promotion_gate(&failed_stage).expect_err("must halt promotion");
    assert_eq!(issue, DynamicIssue::SoakGapOrFailure);
    assert!(!verdict.promoted);
    assert_eq!(verdict.retained_raw_diagnostics, raw_diag);

    let soak_gap = LatticePromotionGateInput {
        stages: vec![LatticeStageOutcome {
            stage_id: "raft-dynamic".into(),
            passed: true,
            diagnostic_ref: ref_of("ok"),
        }],
        observed_soak_gap_ms: 2_500,
        max_soak_gap_ms: 1_000,
        provenance_mode: "fresh-execution".into(),
        retained_raw_diagnostics: raw_diag.clone(),
    };
    let (issue, verdict) = evaluate_lattice_promotion_gate(&soak_gap).expect_err("soak gap halts promotion");
    assert_eq!(issue, DynamicIssue::SoakGapOrFailure);
    assert!(!verdict.promoted);
    assert_eq!(verdict.retained_raw_diagnostics, raw_diag);

    let cassette = LatticePromotionGateInput {
        stages: vec![LatticeStageOutcome {
            stage_id: "raft-dynamic".into(),
            passed: true,
            diagnostic_ref: ref_of("ok"),
        }],
        observed_soak_gap_ms: 50,
        max_soak_gap_ms: 1_000,
        provenance_mode: "cassette-replay".into(),
        retained_raw_diagnostics: raw_diag,
    };
    let (issue, verdict) = evaluate_lattice_promotion_gate(&cassette).expect_err("cassette cannot promote");
    assert_eq!(issue, DynamicIssue::CassetteReplayDenied);
    assert!(!verdict.promoted);
}

// Control (11): Zero-progress actor run, stale-incarnation write, and unauthorized dial -> DENIED.
// r[verify molten.addressable_actor.cross_host_wasm_failover_proof]
#[test]
fn control_11_zero_progress_stale_incarnation_and_unauthorized_dial_are_denied() {
    let base = ActorFailoverRun {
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
    assert_eq!(judge_actor_failover(&zero_progress), Err(DynamicIssue::ZeroProgressActorDenied));

    let mut stale_write = base.clone();
    stale_write.stale_incarnation_commits_accepted = 1;
    assert_eq!(judge_actor_failover(&stale_write), Err(DynamicIssue::StaleIncarnationDenied));

    let mut unauthorized_dial = base;
    unauthorized_dial.unauthorized_dials_accepted = 1;
    assert_eq!(judge_actor_failover(&unauthorized_dial), Err(DynamicIssue::UnauthorizedDialDenied));
}
