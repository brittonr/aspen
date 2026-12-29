use std::collections::BTreeMap;
use std::collections::BTreeSet;

use super::fixtures::binding_ref;
use super::fixtures::multi_host_declaration;
use super::fixtures::nixos_vm_declaration;
use super::fixtures::reader_for;
use super::fixtures::ref_of;
use super::run_fixtures::build_dynamic_run;
use super::run_fixtures::build_family_artifact;
use crate::testbed::dynamic_evidence::bundle::DynamicIssue;
use crate::testbed::dynamic_evidence::bundle::assemble_dynamic_bundle;
use crate::testbed::dynamic_evidence::bundle::assemble_dynamic_bundle_within;
use crate::testbed::dynamic_evidence::bundle::verify_dynamic_evidence_bundle;
use crate::testbed::dynamic_evidence::classes::CROSS_HOST_FAMILIES;
use crate::testbed::dynamic_evidence::classes::DYNAMIC_EVIDENCE_CLASSES;
use crate::testbed::dynamic_evidence::classes::DynamicRunKind;
use crate::testbed::dynamic_evidence::classes::NIXOS_VM_FAMILIES;
use crate::testbed::dynamic_evidence::classes::is_static_production_class;
use crate::testbed::dynamic_evidence::preflight::ActorFailoverRun;
use crate::testbed::dynamic_evidence::preflight::DirectPathStatus;
use crate::testbed::dynamic_evidence::preflight::LatticePromotionGateInput;
use crate::testbed::dynamic_evidence::preflight::LatticeStageOutcome;
use crate::testbed::dynamic_evidence::preflight::NatClass;
use crate::testbed::dynamic_evidence::preflight::NetworkPreflightInput;
use crate::testbed::dynamic_evidence::preflight::evaluate_lattice_promotion_gate;
use crate::testbed::dynamic_evidence::preflight::evaluate_network_preflight;
use crate::testbed::dynamic_evidence::preflight::judge_actor_failover;
use crate::testbed::dynamic_evidence::producers::CapabilityFamilyId;
use crate::testbed::dynamic_evidence::producers::FamilyRowStatus;
use crate::testbed::dynamic_evidence::producers::evaluate_capability_rows;
use crate::testbed::dynamic_evidence::producers::verify_family_evidence;

// r[verify molten.consensus.multihost_dynamic_raft_qualification]
// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn dynamic_classes_disjoint_from_static_and_match_capabilities_json() {
    for class in DYNAMIC_EVIDENCE_CLASSES {
        assert!(!is_static_production_class(class), "dynamic class overlaps static allowlist: {class}");
    }
    let mapping_bytes =
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/config/capability-report/capabilities.json"));
    let mapping: serde_json::Value = serde_json::from_slice(mapping_bytes).expect("parse capabilities.json");
    let mut vm_rows = BTreeSet::new();
    let mut cross_rows = BTreeSet::new();
    for cap in mapping["capabilities"].as_array().expect("capabilities array") {
        for family in cap["families"].as_array().expect("families array") {
            let id = family["id"].as_str().expect("family id");
            match family["environment"].as_str().expect("environment") {
                "nixos-vm" => {
                    vm_rows.insert(id.to_owned());
                    assert!(CapabilityFamilyId::parse(id).is_some(), "missing nixos-vm producer for {id}");
                }
                "cross-host" => {
                    cross_rows.insert(id.to_owned());
                    assert!(CapabilityFamilyId::parse(id).is_some(), "missing cross-host producer for {id}");
                }
                _ => {}
            }
        }
    }
    let expected_vm: BTreeSet<String> = NIXOS_VM_FAMILIES.iter().map(|s| (*s).to_owned()).collect();
    let expected_cross: BTreeSet<String> = CROSS_HOST_FAMILIES.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(vm_rows, expected_vm);
    assert_eq!(cross_rows, expected_cross);
}

// r[verify molten.consensus.multihost_dynamic_raft_qualification]
#[test]
fn valid_dynamic_reconfig_and_disk_loss_bundles_pass_and_enforce_128mib_budget() {
    let decl = multi_host_declaration();
    let binding = binding_ref();
    for (class, run_id, kind) in [
        ("dynamic-reconfiguration-3-4-3", "run-reconfig-3-4-3", DynamicRunKind::DynamicReconfiguration343),
        ("dynamic-single-member-disk-loss", "run-disk-loss", DynamicRunKind::SingleMemberDiskLoss),
        ("dynamic-partition-recovery", "run-partition", DynamicRunKind::Partition),
        ("dynamic-process-kill-recovery", "run-kill", DynamicRunKind::ProcessKill),
        ("dynamic-vm-reboot-recovery", "run-reboot", DynamicRunKind::VmReboot),
    ] {
        let (input, files) = build_dynamic_run(&decl, class, run_id, kind, &binding);
        let mut rdr = reader_for(&files);
        let assembled = assemble_dynamic_bundle(&input, &decl, &mut rdr).expect("assemble valid dynamic bundle");
        let mut verify_rdr = reader_for(&files);
        let verified_ref = verify_dynamic_evidence_bundle(&assembled.bundle, &decl, &mut verify_rdr)
            .expect("verify valid dynamic bundle");
        assert_eq!(verified_ref, assembled.evidence_ref);
    }

    // Verify bounded <=128 MiB re-read budget fails closed when exceeded.
    let (input, files) = build_dynamic_run(
        &decl,
        "dynamic-single-member-disk-loss",
        "run-budget",
        DynamicRunKind::SingleMemberDiskLoss,
        &binding,
    );
    let mut rdr = reader_for(&files);
    assert_eq!(assemble_dynamic_bundle_within(&input, &decl, &mut rdr, 64), Err(DynamicIssue::JudgedBytes));
}

// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn all_nine_per_family_producers_populate_matching_rows_and_leave_unexecuted_not_recorded() {
    let binding = binding_ref();
    let vm_decl = nixos_vm_declaration();
    let vm_families = [
        CapabilityFamilyId::DurableRestartNixosVm,
        CapabilityFamilyId::PostEffectUncertaintyNixosVm,
        CapabilityFamilyId::FrameAndFencingNixosVm,
        CapabilityFamilyId::RestoreCurrentAdmissionNixosVm,
        CapabilityFamilyId::QuorumLossAndRecoveryNixosVm,
    ];
    for family in vm_families {
        let (artifact, files) = build_family_artifact(family, &vm_decl, &binding);
        let mut rdr = reader_for(&files);
        let verified = verify_family_evidence(family, &artifact, &vm_decl, &binding, &mut rdr)
            .expect("valid nixos-vm family artifact");
        assert_eq!(verified.family_id, family.as_str());
        assert_eq!(verified.binding_ref, binding);
    }

    // Partial execution on multi-host-lan: execute 2 cross-host rows, leave remaining 2 unexecuted.
    let lan_decl = multi_host_declaration();
    let cross_families = [
        CapabilityFamilyId::DurableRestartCrossHost,
        CapabilityFamilyId::PostEffectUncertaintyCrossHost,
        CapabilityFamilyId::RemoteFrameCrossHost,
        CapabilityFamilyId::QuorumLossAndRecoveryCrossHost,
    ];
    let (durable, _) = build_family_artifact(CapabilityFamilyId::DurableRestartCrossHost, &lan_decl, &binding);
    let (raft, raft_files) =
        build_family_artifact(CapabilityFamilyId::QuorumLossAndRecoveryCrossHost, &lan_decl, &binding);
    let supplied = BTreeMap::from([
        (CapabilityFamilyId::DurableRestartCrossHost, durable),
        (CapabilityFamilyId::QuorumLossAndRecoveryCrossHost, raft),
    ]);
    let mut rdr = reader_for(&raft_files);
    let rows = evaluate_capability_rows(&cross_families, &supplied, &lan_decl, &binding, &mut rdr);
    assert_eq!(rows[&CapabilityFamilyId::DurableRestartCrossHost].status_label(), "bounded-observed");
    assert_eq!(rows[&CapabilityFamilyId::QuorumLossAndRecoveryCrossHost].status_label(), "bounded-observed");
    assert_eq!(rows[&CapabilityFamilyId::PostEffectUncertaintyCrossHost], FamilyRowStatus::NotRecorded);
    assert_eq!(rows[&CapabilityFamilyId::RemoteFrameCrossHost], FamilyRowStatus::NotRecorded);

    // Also verify the remaining 2 cross-host families pass when executed.
    for family in [
        CapabilityFamilyId::PostEffectUncertaintyCrossHost,
        CapabilityFamilyId::RemoteFrameCrossHost,
    ] {
        let (artifact, files) = build_family_artifact(family, &lan_decl, &binding);
        let mut rdr = reader_for(&files);
        verify_family_evidence(family, &artifact, &lan_decl, &binding, &mut rdr).expect("valid cross-host family");
    }
}

// r[verify molten.testing_harness.lattice_golden_multihost_workflow]
// r[verify molten.addressable_actor.cross_host_wasm_failover_proof]
#[test]
fn network_preflight_actor_failover_and_promotion_gate_positive_paths() {
    let report = evaluate_network_preflight(&NetworkPreflightInput {
        environment: "onix-home-lan-4vm-dynamic-v1".into(),
        relay_url: "https://relay.lan.internal:3340".into(),
        relay_reachable: true,
        relay_rtt_ms: Some(2),
        nat_class: NatClass::NoneDirectLan,
        direct_path_status: DirectPathStatus::DirectUpgraded,
        observed_peer_rtt_max_ms: Some(8),
        declared_rtt_max_ms: 100,
    });
    assert!(report.ready_for_campaign);
    assert!(report.advisory_only);
    assert!(!report.substitutes_for_placement_readback);

    let failover = ActorFailoverRun {
        caller_host: "britton-desktop".into(),
        initial_owner: "aspen1".into(),
        failover_owner: "aspen3".into(),
        returned_owner: "aspen1".into(),
        committed_before_failover: 15,
        committed_during_failover: 12,
        committed_after_return: 18,
        duplicate_committed_effects: 0,
        stale_incarnation_commits_accepted: 0,
        unauthorized_dials_accepted: 0,
        uncertain_classified_honestly: true,
        replay_complete_offline_verified: true,
    };
    assert_eq!(judge_actor_failover(&failover), Ok(()));

    let gate = LatticePromotionGateInput {
        stages: vec![
            LatticeStageOutcome {
                stage_id: "raft-dynamic".into(),
                passed: true,
                diagnostic_ref: ref_of("stage-raft"),
            },
            LatticeStageOutcome {
                stage_id: "actor-failover".into(),
                passed: true,
                diagnostic_ref: ref_of("stage-actor"),
            },
        ],
        observed_soak_gap_ms: 120,
        max_soak_gap_ms: 1_000,
        provenance_mode: "fresh-execution".into(),
        retained_raw_diagnostics: vec![ref_of("raw-log")],
    };
    let verdict = evaluate_lattice_promotion_gate(&gate).expect("promotion passes");
    assert!(verdict.promoted);
    assert_eq!(verdict.denial, None);
}
