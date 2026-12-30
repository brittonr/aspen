pub fn build_dynamic_run(
    decl: &crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration,
    class: &str,
    run_id: &str,
    run_kind: crate::testbed::dynamic_evidence::classes::DynamicRunKind,
    binding: &str,
) -> (crate::testbed::dynamic_evidence::bundle::DynamicInput, super::fixtures::Files) {
    let mut files = super::fixtures::Files::new();
    let backend = match decl.execution_rail {
        crate::testbed::dynamic_evidence::declaration::ExecutionRail::MultiHostLan => "direct-lan",
        crate::testbed::dynamic_evidence::declaration::ExecutionRail::HermeticNixosVm => "nixos-vm-vlan",
    };
    let selection = crate::testbed::dynamic_evidence::content::DynamicRunSelection {
        schema: crate::testbed::dynamic_evidence::classes::DYNAMIC_SELECTION_SCHEMA.into(),
        run_id: run_id.into(),
        environment: decl.environment.clone(),
        aspen_rev: super::fixtures::REV.into(),
        source_binding_ref: binding.into(),
        profile_version: crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION.into(),
        execution_rail: decl.execution_rail.as_str().into(),
        network_backend: backend.into(),
        run_kind,
        hosts: decl
            .hosts
            .iter()
            .map(|h| crate::testbed::dynamic_evidence::content::DynamicSelectedHost {
                node_id: h.node_id.clone(),
                endpoint: h.endpoint(),
                physical_host: h.physical_host.clone(),
                fault_domain: h.fault_domain.clone(),
                probe_public_key: None,
            })
            .collect(),
        reconfiguration_sequence: decl.membership.reconfiguration_sequence.clone(),
        controller_client_public_key: None,
    };
    let selection_bytes = serde_json::to_vec_pretty(&selection).expect("selection json");
    let selection_ref = crate::live_reliability::campaign::digest(&selection_bytes);
    files.insert(format!("{run_id}/{}", crate::testbed::dynamic_evidence::content::SELECTION_FILE), selection_bytes);

    let summary = crate::testbed::dynamic_evidence::content::DynamicRunSummary {
        schema: crate::testbed::dynamic_evidence::classes::DYNAMIC_SUMMARY_SCHEMA.into(),
        run_id: run_id.into(),
        environment: decl.environment.clone(),
        aspen_rev: super::fixtures::REV.into(),
        mode: "live".into(),
        profile_version: crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION.into(),
        source_binding_ref: binding.into(),
        classification: crate::testbed::dynamic_evidence::content::BOUNDED_LIVE_VALID.into(),
        selection_ref,
        run_kind,
        execution_rail: decl.execution_rail.as_str().into(),
        network_backend: backend.into(),
        soak_gap_ms: Some(120),
        max_soak_gap_ms: Some(1_000),
    };
    files.insert(
        format!("{run_id}/{}", crate::testbed::dynamic_evidence::content::SUMMARY_FILE),
        serde_json::to_vec_pretty(&summary).expect("summary json"),
    );

    for (idx, host) in decl.hosts.iter().enumerate() {
        let challenge = crate::live_reliability::authority::Challenge {
            nonce: [idx as u8 + 1; 32],
            node_id: host.node_id.clone(),
            endpoint: host.endpoint(),
            source_binding_ref: binding.into(),
            startup_ref: super::fixtures::ref_of(&format!("startup:{}", host.member)),
            health_ref: super::fixtures::ref_of(&format!("health:{}", host.member)),
        };
        let state = crate::live_reliability::authority::ProbeState {
            grant_ref: super::fixtures::ref_of(&format!("grant:{}", host.member)),
            generation: 1,
            group_ref: super::fixtures::ref_of("group"),
            membership_ref: super::fixtures::ref_of("membership"),
            transport_session_ref: super::fixtures::ref_of("session"),
            bootstrap_ref: super::fixtures::ref_of("bootstrap"),
            ready: true,
        };
        let signed_probe = crate::live_reliability::authority::signed_probe_fixture(
            &super::fixtures::member_key(idx as u8),
            challenge.clone(),
            state,
        );
        let readiness = crate::testbed::dynamic_evidence::content::DynamicMemberReadiness {
            node_id: host.node_id.clone(),
            endpoint: host.endpoint(),
            source_binding_ref: binding.into(),
            startup_ref: challenge.startup_ref,
            health_ref: challenge.health_ref,
            signed_probe,
        };
        const MAX_FIXTURE_FILES: usize = 128;
        if files.len() < MAX_FIXTURE_FILES {
            files.insert(
                format!("{run_id}/readiness/{}.json", host.member),
                serde_json::to_vec_pretty(&readiness).expect("readiness json"),
            );
        }
    }

    let action_payload = crate::testbed::dynamic_evidence::content::DynamicControllerActionPayload {
        run_id: run_id.into(),
        environment: decl.environment.clone(),
        source_binding_ref: binding.into(),
        run_kind,
    };
    let authorization = crate::live_reliability::authority::sign_invocation(
        &super::fixtures::controller_key(),
        &super::fixtures::ref_of("controller-scope"),
        &action_payload,
        [55; 32],
        3,
    )
    .expect("sign controller action");
    files.insert(
        format!("{run_id}/{}", crate::testbed::dynamic_evidence::content::CONTROLLER_ACTION_FILE),
        serde_json::to_vec_pretty(&crate::testbed::dynamic_evidence::content::DynamicControllerAction {
            payload: action_payload,
            authorization,
        })
        .expect("controller action"),
    );

    if decl.placement_readback.required {
        files.insert(
            format!("{run_id}/{}", crate::testbed::dynamic_evidence::content::PLACEMENT_FILE),
            serde_json::to_vec_pretty(&super::fixtures::valid_placement(decl)).expect("placement"),
        );
    }
    if run_kind == crate::testbed::dynamic_evidence::classes::DynamicRunKind::SingleMemberDiskLoss {
        let proof = crate::testbed::dynamic_evidence::content::DiskLossRebuildProof {
            wiped_member: decl.hosts[3].member.clone(),
            wiped_raft_store_empty: true,
            preserved_identity_and_keys: true,
            fence_term: 7,
            max_reported_term: 5,
            caught_up_commit_term: 8,
            trigger_mechanism: "single-member-disk-loss".into(),
        };
        files.insert(
            format!("{run_id}/{}", crate::testbed::dynamic_evidence::content::DISK_LOSS_FILE),
            serde_json::to_vec_pretty(&proof).expect("disk loss"),
        );
    }
    if run_kind == crate::testbed::dynamic_evidence::classes::DynamicRunKind::DynamicReconfiguration343 {
        let proof = crate::testbed::dynamic_evidence::content::ReconfigurationProof {
            observed_sequence: vec![3, 4, 3],
            added_voter: decl.hosts[3].member.clone(),
            removed_voter: decl.hosts[0].member.clone(),
            single_server_step_only: true,
            zero_safety_violations: true,
            committed_writes_linearizable: 240,
        };
        files.insert(
            format!("{run_id}/{}", crate::testbed::dynamic_evidence::content::RECONFIG_FILE),
            serde_json::to_vec_pretty(&proof).expect("reconfig"),
        );
    }

    let artifacts = files
        .keys()
        .map(|path| crate::live_reliability::campaign::bundle::Locator {
            role: path.strip_prefix(&format!("{run_id}/")).unwrap_or(path).replace('/', ":"),
            path: path.clone(),
        })
        .collect();
    let input = crate::testbed::dynamic_evidence::bundle::DynamicInput {
        schema: crate::testbed::dynamic_evidence::classes::DYNAMIC_BUNDLE_INPUT_SCHEMA.into(),
        profile_version: crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION.into(),
        class: class.into(),
        environment: decl.environment.clone(),
        aspen_rev: super::fixtures::REV.into(),
        binding_ref: binding.into(),
        declaration_ref: decl.declaration_ref.clone(),
        entries: vec![crate::testbed::dynamic_evidence::bundle::DynamicRun {
            run_id: run_id.into(),
            artifacts,
        }],
    };
    (input, files)
}

pub fn build_family_artifact(
    family: crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId,
    decl: &crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration,
    binding: &str,
) -> (crate::testbed::dynamic_evidence::family_model::FamilyEvidenceArtifact, super::fixtures::Files) {
    let mut files = super::fixtures::Files::new();
    let backend = match decl.execution_rail {
        crate::testbed::dynamic_evidence::declaration::ExecutionRail::MultiHostLan => "direct-lan",
        crate::testbed::dynamic_evidence::declaration::ExecutionRail::HermeticNixosVm => "nixos-vm-vlan",
    };
    let header = crate::testbed::dynamic_evidence::family_model::FamilyEvidenceHeader {
        schema: crate::testbed::dynamic_evidence::classes::FAMILY_EVIDENCE_SCHEMA.into(),
        capability_id: family.capability_id().into(),
        family_id: family.as_str().into(),
        environment: family.environment(),
        execution_rail: decl.execution_rail.as_str().into(),
        network_backend: backend.into(),
        provenance_mode: "fresh-execution".into(),
        binding_ref: binding.into(),
        declaration_ref: decl.declaration_ref.clone(),
        selection_ref: super::fixtures::ref_of(&format!("selection:{}", family.as_str())),
        evidence_kind: family.expected_evidence_kind(),
        producer_id: format!("native-producer:{}", family.as_str()),
    };
    let payload = match family {
        crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::DurableRestartNixosVm
        | crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::DurableRestartCrossHost => {
            let store_ref = super::fixtures::ref_of("redb-durable-store-post-restart");
            crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload::DurableRestart {
                pre_restart_store_ref: store_ref.clone(),
                post_restart_store_ref: store_ref,
                committed_records_verified: 42,
                independent_readback_host: decl.hosts[0].physical_host.clone(),
            }
        }
        crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::PostEffectUncertaintyNixosVm
        | crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::PostEffectUncertaintyCrossHost => {
            crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload::PostEffectUncertainty {
                external_observer_host: decl.hosts[1].physical_host.clone(),
                effect_observed_ref: super::fixtures::ref_of("external-effect-side-effect"),
                classified_uncertain: true,
                silent_replays: 0,
            }
        }
        crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::FrameAndFencingNixosVm
        | crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::RemoteFrameCrossHost => {
            crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload::TransportFrameAndFencing {
                sender_endpoint: decl.hosts[0].endpoint(),
                receiver_endpoint: decl.hosts[1].endpoint(),
                transport_path: backend.into(),
                authenticated_frames_verified: 64,
                wrong_peer_denied: true,
                stale_generation_denied: true,
                clean_teardown_verified: true,
            }
        }
        crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::RestoreCurrentAdmissionNixosVm => {
            let adm_ref = super::fixtures::ref_of("current-world-admission");
            crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload::WorldRestoreCurrentAdmission {
                pre_restart_admission_ref: adm_ref.clone(),
                restored_admission_ref: adm_ref,
                stale_admission_denied: true,
                deterministic_continuation_verified: true,
            }
        }
        crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::QuorumLossAndRecoveryNixosVm
        | crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::QuorumLossAndRecoveryCrossHost => {
            let (input, run_files) = build_dynamic_run(
                decl,
                "dynamic-single-member-disk-loss",
                "run-disk-loss-1",
                crate::testbed::dynamic_evidence::classes::DynamicRunKind::SingleMemberDiskLoss,
                binding,
            );
            let assembled = {
                let mut rdr = super::fixtures::reader_for(&run_files);
                crate::testbed::dynamic_evidence::assemble_dynamic_bundle(&input, decl, &mut rdr)
                    .expect("assemble dynamic bundle")
            };
            files = run_files;
            crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload::ControlPlaneRaftDynamic {
                dynamic_bundle: assembled.bundle,
            }
        }
    };
    let placement_readback = (family.environment() == crate::capability_qualification::Environment::CrossHost)
        .then(|| super::fixtures::valid_placement(decl));
    let controller_signature = crate::live_reliability::authority::sign_invocation(
        &super::fixtures::controller_key(),
        &super::fixtures::ref_of("family-scope"),
        &header,
        [44; 32],
        1,
    )
    .expect("sign family header");
    (
        crate::testbed::dynamic_evidence::family_model::FamilyEvidenceArtifact {
            header,
            placement_readback,
            payload,
            controller_signature,
        },
        files,
    )
}
