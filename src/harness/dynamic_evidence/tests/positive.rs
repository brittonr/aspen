// r[verify molten.consensus.multihost_dynamic_raft_qualification]
// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn dynamic_classes_disjoint_from_static_and_match_capabilities_json() {
    for class in crate::testbed::dynamic_evidence::classes::DYNAMIC_EVIDENCE_CLASSES {
        assert!(
            !crate::testbed::dynamic_evidence::classes::is_static_production_class(class),
            "dynamic class overlaps static allowlist: {class}"
        );
    }
    let mapping_bytes =
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/config/capability-report/capabilities.json"));
    let mapping: serde_json::Value = serde_json::from_slice(mapping_bytes).expect("parse capabilities.json");
    let mut vm_rows = std::collections::BTreeSet::new();
    let mut cross_rows = std::collections::BTreeSet::new();
    for cap in mapping["capabilities"].as_array().expect("capabilities array") {
        for family in cap["families"].as_array().expect("families array") {
            let id = family["id"].as_str().expect("family id");
            match family["environment"].as_str().expect("environment") {
                "nixos-vm" => {
                    vm_rows.insert(id.to_owned());
                    assert!(
                        crate::testbed::dynamic_evidence::producers::CapabilityFamilyId::parse(id).is_some(),
                        "missing nixos-vm producer for {id}"
                    );
                }
                "cross-host" => {
                    cross_rows.insert(id.to_owned());
                    assert!(
                        crate::testbed::dynamic_evidence::producers::CapabilityFamilyId::parse(id).is_some(),
                        "missing cross-host producer for {id}"
                    );
                }
                _ => {}
            }
        }
    }
    let expected_vm: std::collections::BTreeSet<String> = crate::testbed::dynamic_evidence::classes::NIXOS_VM_FAMILIES
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let expected_cross: std::collections::BTreeSet<String> =
        crate::testbed::dynamic_evidence::classes::CROSS_HOST_FAMILIES
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
    assert_eq!(vm_rows, expected_vm);
    assert_eq!(cross_rows, expected_cross);
}

// r[verify molten.consensus.multihost_dynamic_raft_qualification]
#[test]
fn valid_dynamic_reconfig_and_disk_loss_bundles_pass_and_enforce_128mib_budget() {
    let decl = super::fixtures::multi_host_declaration();
    let binding = super::fixtures::binding_ref();
    for (class, run_id, kind) in [
        (
            "dynamic-reconfiguration-3-4-3",
            "run-reconfig-3-4-3",
            crate::testbed::dynamic_evidence::classes::DynamicRunKind::DynamicReconfiguration343,
        ),
        (
            "dynamic-single-member-disk-loss",
            "run-disk-loss",
            crate::testbed::dynamic_evidence::classes::DynamicRunKind::SingleMemberDiskLoss,
        ),
        (
            "dynamic-partition-recovery",
            "run-partition",
            crate::testbed::dynamic_evidence::classes::DynamicRunKind::Partition,
        ),
        (
            "dynamic-process-kill-recovery",
            "run-kill",
            crate::testbed::dynamic_evidence::classes::DynamicRunKind::ProcessKill,
        ),
        (
            "dynamic-vm-reboot-recovery",
            "run-reboot",
            crate::testbed::dynamic_evidence::classes::DynamicRunKind::VmReboot,
        ),
    ] {
        let (input, files) = super::samples::build_dynamic_run(&decl, super::samples::RunRequest {
            class,
            run_id,
            run_kind: kind,
            binding: &binding,
        });
        let mut rdr = super::fixtures::reader_for(&files);
        let assembled = crate::testbed::dynamic_evidence::bundle::assemble_dynamic_bundle(&input, &decl, &mut rdr)
            .expect("assemble valid dynamic bundle");
        let mut verify_rdr = super::fixtures::reader_for(&files);
        let verified_ref = crate::testbed::dynamic_evidence::bundle::verify_dynamic_evidence_bundle(
            &assembled.bundle,
            &decl,
            &mut verify_rdr,
        )
        .expect("verify valid dynamic bundle");
        assert_eq!(verified_ref, assembled.evidence_ref);
    }

    // Verify bounded <=128 MiB re-read budget fails closed when exceeded.
    let (input, files) = super::samples::build_dynamic_run(&decl, super::samples::RunRequest {
        class: "dynamic-single-member-disk-loss",
        run_id: "run-budget",
        run_kind: crate::testbed::dynamic_evidence::classes::DynamicRunKind::SingleMemberDiskLoss,
        binding: &binding,
    });
    let mut rdr = super::fixtures::reader_for(&files);
    assert_eq!(
        crate::testbed::dynamic_evidence::bundle::assemble_dynamic_bundle_within(&input, &decl, &mut rdr, 64),
        Err(crate::testbed::dynamic_evidence::bundle::DynamicIssue::JudgedBytes)
    );
}

// r[verify molten.capability_qualification.native_cross_host_producers]
#[test]
fn all_nine_per_family_producers_populate_matching_rows_and_leave_unexecuted_not_recorded() {
    type Fam = crate::testbed::dynamic_evidence::producers::CapabilityFamilyId;
    type RowStatus = crate::testbed::dynamic_evidence::producers::FamilyRowStatus;

    let binding = super::fixtures::binding_ref();
    let vm_decl = super::fixtures::nixos_vm_declaration();
    let vm_families = [
        Fam::DurableRestartNixosVm,
        Fam::PostEffectUncertaintyNixosVm,
        Fam::FrameAndFencingNixosVm,
        Fam::RestoreCurrentAdmissionNixosVm,
        Fam::QuorumLossAndRecoveryNixosVm,
    ];
    for family in vm_families {
        let (artifact, files) = super::samples::build_family_artifact(family, &vm_decl, &binding);
        let mut rdr = super::fixtures::reader_for(&files);
        let verified = crate::testbed::dynamic_evidence::producers::verify_family_evidence(
            family, &artifact, &vm_decl, &binding, &mut rdr,
        )
        .expect("valid nixos-vm family artifact");
        assert_eq!(verified.family_id, family.as_str());
        assert_eq!(verified.binding_ref, binding);
    }

    // Partial execution on multi-host-lan: execute 2 cross-host rows, leave remaining 2 unexecuted.
    let lan_decl = super::fixtures::multi_host_declaration();
    let cross_families = [
        Fam::DurableRestartCrossHost,
        Fam::PostEffectUncertaintyCrossHost,
        Fam::RemoteFrameCrossHost,
        Fam::QuorumLossAndRecoveryCrossHost,
    ];
    let (durable, _) = super::samples::build_family_artifact(Fam::DurableRestartCrossHost, &lan_decl, &binding);
    let (raft, raft_files) =
        super::samples::build_family_artifact(Fam::QuorumLossAndRecoveryCrossHost, &lan_decl, &binding);
    let supplied = std::collections::BTreeMap::from([
        (Fam::DurableRestartCrossHost, durable),
        (Fam::QuorumLossAndRecoveryCrossHost, raft),
    ]);
    let mut rdr = super::fixtures::reader_for(&raft_files);
    let rows = crate::testbed::dynamic_evidence::producers::evaluate_capability_rows(
        &cross_families,
        &supplied,
        &lan_decl,
        &binding,
        &mut rdr,
    );
    assert_eq!(rows[&Fam::DurableRestartCrossHost].status_label(), "bounded-observed");
    assert_eq!(rows[&Fam::QuorumLossAndRecoveryCrossHost].status_label(), "bounded-observed");
    assert_eq!(rows[&Fam::PostEffectUncertaintyCrossHost], RowStatus::NotRecorded);
    assert_eq!(rows[&Fam::RemoteFrameCrossHost], RowStatus::NotRecorded);

    // Also verify the remaining 2 cross-host families pass when executed.
    for family in [Fam::PostEffectUncertaintyCrossHost, Fam::RemoteFrameCrossHost] {
        let (artifact, files) = super::samples::build_family_artifact(family, &lan_decl, &binding);
        let mut rdr = super::fixtures::reader_for(&files);
        crate::testbed::dynamic_evidence::producers::verify_family_evidence(
            family, &artifact, &lan_decl, &binding, &mut rdr,
        )
        .expect("valid cross-host family");
    }
}

// r[verify molten.testing_harness.lattice_golden_multihost_workflow]
// r[verify molten.addressable_actor.cross_host_wasm_failover_proof]
#[test]
fn network_preflight_actor_failover_and_promotion_gate_positive_paths() {
    let report = crate::testbed::dynamic_evidence::preflight::evaluate_network_preflight(
        &crate::testbed::dynamic_evidence::preflight::NetworkPreflightInput {
            environment: "onix-home-lan-4vm-dynamic-v1".into(),
            relay_url: "https://relay.lan.internal:3340".into(),
            relay_reachable: true,
            relay_rtt_ms: Some(2),
            nat_class: crate::testbed::dynamic_evidence::preflight::NatClass::NoneDirectLan,
            direct_path_status: crate::testbed::dynamic_evidence::preflight::DirectPathStatus::DirectUpgraded,
            observed_peer_rtt_max_ms: Some(8),
            declared_rtt_max_ms: 100,
        },
    );
    assert!(report.ready_for_campaign);
    assert!(report.advisory_only);
    assert!(!report.substitutes_for_placement_readback);

    let failover = crate::testbed::dynamic_evidence::preflight::ActorFailoverRun {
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
    assert_eq!(crate::testbed::dynamic_evidence::preflight::judge_actor_failover(&failover), Ok(()));

    let gate = crate::testbed::dynamic_evidence::preflight::LatticePromotionGateInput {
        stages: vec![
            crate::testbed::dynamic_evidence::preflight::LatticeStageOutcome {
                stage_id: "raft-dynamic".into(),
                passed: true,
                diagnostic_ref: super::fixtures::ref_of("stage-raft"),
            },
            crate::testbed::dynamic_evidence::preflight::LatticeStageOutcome {
                stage_id: "actor-failover".into(),
                passed: true,
                diagnostic_ref: super::fixtures::ref_of("stage-actor"),
            },
        ],
        observed_soak_gap_ms: 120,
        max_soak_gap_ms: 1_000,
        provenance_mode: "fresh-execution".into(),
        retained_raw_diagnostics: vec![super::fixtures::ref_of("raw-log")],
    };
    let verdict =
        crate::testbed::dynamic_evidence::preflight::evaluate_lattice_promotion_gate(&gate).expect("promotion passes");
    assert!(verdict.promoted);
    assert_eq!(verdict.denial, None);
}
