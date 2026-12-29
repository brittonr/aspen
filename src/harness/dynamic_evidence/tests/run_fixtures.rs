use super::fixtures::Files;
use super::fixtures::REV;
use super::fixtures::controller_key;
use super::fixtures::member_key;
use super::fixtures::reader_for;
use super::fixtures::ref_of;
use super::fixtures::valid_placement;
use crate::capability_qualification::Environment;
use crate::live_reliability::authority::Challenge;
use crate::live_reliability::authority::ProbeState;
use crate::live_reliability::campaign::bundle::Locator;
use crate::testbed::dynamic_evidence::bundle::DynamicInput;
use crate::testbed::dynamic_evidence::bundle::DynamicRun;
use crate::testbed::dynamic_evidence::classes::DYNAMIC_BUNDLE_INPUT_SCHEMA;
use crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION;
use crate::testbed::dynamic_evidence::classes::DYNAMIC_SELECTION_SCHEMA;
use crate::testbed::dynamic_evidence::classes::DYNAMIC_SUMMARY_SCHEMA;
use crate::testbed::dynamic_evidence::classes::DynamicRunKind;
use crate::testbed::dynamic_evidence::classes::FAMILY_EVIDENCE_SCHEMA;
use crate::testbed::dynamic_evidence::content::BOUNDED_LIVE_VALID;
use crate::testbed::dynamic_evidence::content::CONTROLLER_ACTION_FILE;
use crate::testbed::dynamic_evidence::content::DISK_LOSS_FILE;
use crate::testbed::dynamic_evidence::content::DiskLossRebuildProof;
use crate::testbed::dynamic_evidence::content::DynamicControllerAction;
use crate::testbed::dynamic_evidence::content::DynamicControllerActionPayload;
use crate::testbed::dynamic_evidence::content::DynamicMemberReadiness;
use crate::testbed::dynamic_evidence::content::DynamicRunSelection;
use crate::testbed::dynamic_evidence::content::DynamicRunSummary;
use crate::testbed::dynamic_evidence::content::DynamicSelectedHost;
use crate::testbed::dynamic_evidence::content::PLACEMENT_FILE;
use crate::testbed::dynamic_evidence::content::RECONFIG_FILE;
use crate::testbed::dynamic_evidence::content::ReconfigurationProof;
use crate::testbed::dynamic_evidence::content::SELECTION_FILE;
use crate::testbed::dynamic_evidence::content::SUMMARY_FILE;
use crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration;
use crate::testbed::dynamic_evidence::declaration::ExecutionRail;
use crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId;
use crate::testbed::dynamic_evidence::family_model::FamilyEvidenceArtifact;
use crate::testbed::dynamic_evidence::family_model::FamilyEvidenceHeader;
use crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload;

pub fn build_dynamic_run(
    decl: &DynamicEnvironmentDeclaration,
    class: &str,
    run_id: &str,
    run_kind: DynamicRunKind,
    binding: &str,
) -> (DynamicInput, Files) {
    let mut files = Files::new();
    let backend = match decl.execution_rail {
        ExecutionRail::MultiHostLan => "direct-lan",
        ExecutionRail::HermeticNixosVm => "nixos-vm-vlan",
    };
    let selection = DynamicRunSelection {
        schema: DYNAMIC_SELECTION_SCHEMA.into(),
        run_id: run_id.into(),
        environment: decl.environment.clone(),
        aspen_rev: REV.into(),
        source_binding_ref: binding.into(),
        profile_version: DYNAMIC_PROFILE_VERSION.into(),
        execution_rail: decl.execution_rail.as_str().into(),
        network_backend: backend.into(),
        run_kind,
        hosts: decl
            .hosts
            .iter()
            .map(|h| DynamicSelectedHost {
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
    files.insert(format!("{run_id}/{SELECTION_FILE}"), selection_bytes);

    let summary = DynamicRunSummary {
        schema: DYNAMIC_SUMMARY_SCHEMA.into(),
        run_id: run_id.into(),
        environment: decl.environment.clone(),
        aspen_rev: REV.into(),
        mode: "live".into(),
        profile_version: DYNAMIC_PROFILE_VERSION.into(),
        source_binding_ref: binding.into(),
        classification: BOUNDED_LIVE_VALID.into(),
        selection_ref,
        run_kind,
        execution_rail: decl.execution_rail.as_str().into(),
        network_backend: backend.into(),
        soak_gap_ms: Some(120),
        max_soak_gap_ms: Some(1_000),
    };
    files.insert(format!("{run_id}/{SUMMARY_FILE}"), serde_json::to_vec_pretty(&summary).expect("summary json"));

    for (idx, host) in decl.hosts.iter().enumerate() {
        let challenge = Challenge {
            nonce: [idx as u8 + 1; 32],
            node_id: host.node_id.clone(),
            endpoint: host.endpoint(),
            source_binding_ref: binding.into(),
            startup_ref: ref_of(&format!("startup:{}", host.member)),
            health_ref: ref_of(&format!("health:{}", host.member)),
        };
        let state = ProbeState {
            grant_ref: ref_of(&format!("grant:{}", host.member)),
            generation: 1,
            group_ref: ref_of("group"),
            membership_ref: ref_of("membership"),
            transport_session_ref: ref_of("session"),
            bootstrap_ref: ref_of("bootstrap"),
            ready: true,
        };
        let signed_probe =
            crate::live_reliability::authority::signed_probe_fixture(&member_key(idx as u8), challenge.clone(), state);
        let readiness = DynamicMemberReadiness {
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

    let action_payload = DynamicControllerActionPayload {
        run_id: run_id.into(),
        environment: decl.environment.clone(),
        source_binding_ref: binding.into(),
        run_kind,
    };
    let authorization = crate::live_reliability::authority::sign_invocation(
        &controller_key(),
        &ref_of("controller-scope"),
        &action_payload,
        [55; 32],
        3,
    )
    .expect("sign controller action");
    files.insert(
        format!("{run_id}/{CONTROLLER_ACTION_FILE}"),
        serde_json::to_vec_pretty(&DynamicControllerAction {
            payload: action_payload,
            authorization,
        })
        .expect("controller action"),
    );

    if decl.placement_readback.required {
        files.insert(
            format!("{run_id}/{PLACEMENT_FILE}"),
            serde_json::to_vec_pretty(&valid_placement(decl)).expect("placement"),
        );
    }
    if run_kind == DynamicRunKind::SingleMemberDiskLoss {
        let proof = DiskLossRebuildProof {
            wiped_member: decl.hosts[3].member.clone(),
            wiped_raft_store_empty: true,
            preserved_identity_and_keys: true,
            fence_term: 7,
            max_reported_term: 5,
            caught_up_commit_term: 8,
            trigger_mechanism: "single-member-disk-loss".into(),
        };
        files.insert(format!("{run_id}/{DISK_LOSS_FILE}"), serde_json::to_vec_pretty(&proof).expect("disk loss"));
    }
    if run_kind == DynamicRunKind::DynamicReconfiguration343 {
        let proof = ReconfigurationProof {
            observed_sequence: vec![3, 4, 3],
            added_voter: decl.hosts[3].member.clone(),
            removed_voter: decl.hosts[0].member.clone(),
            single_server_step_only: true,
            zero_safety_violations: true,
            committed_writes_linearizable: 240,
        };
        files.insert(format!("{run_id}/{RECONFIG_FILE}"), serde_json::to_vec_pretty(&proof).expect("reconfig"));
    }

    let artifacts = files
        .keys()
        .map(|path| Locator {
            role: path.strip_prefix(&format!("{run_id}/")).unwrap_or(path).replace('/', ":"),
            path: path.clone(),
        })
        .collect();
    let input = DynamicInput {
        schema: DYNAMIC_BUNDLE_INPUT_SCHEMA.into(),
        profile_version: DYNAMIC_PROFILE_VERSION.into(),
        class: class.into(),
        environment: decl.environment.clone(),
        aspen_rev: REV.into(),
        binding_ref: binding.into(),
        declaration_ref: decl.declaration_ref.clone(),
        entries: vec![DynamicRun {
            run_id: run_id.into(),
            artifacts,
        }],
    };
    (input, files)
}

pub fn build_family_artifact(
    family: CapabilityFamilyId,
    decl: &DynamicEnvironmentDeclaration,
    binding: &str,
) -> (FamilyEvidenceArtifact, Files) {
    let mut files = Files::new();
    let backend = match decl.execution_rail {
        ExecutionRail::MultiHostLan => "direct-lan",
        ExecutionRail::HermeticNixosVm => "nixos-vm-vlan",
    };
    let header = FamilyEvidenceHeader {
        schema: FAMILY_EVIDENCE_SCHEMA.into(),
        capability_id: family.capability_id().into(),
        family_id: family.as_str().into(),
        environment: family.environment(),
        execution_rail: decl.execution_rail.as_str().into(),
        network_backend: backend.into(),
        provenance_mode: "fresh-execution".into(),
        binding_ref: binding.into(),
        declaration_ref: decl.declaration_ref.clone(),
        selection_ref: ref_of(&format!("selection:{}", family.as_str())),
        evidence_kind: family.expected_evidence_kind(),
        producer_id: format!("native-producer:{}", family.as_str()),
    };
    let payload = match family {
        CapabilityFamilyId::DurableRestartNixosVm | CapabilityFamilyId::DurableRestartCrossHost => {
            let store_ref = ref_of("redb-durable-store-post-restart");
            FamilyEvidencePayload::DurableRestart {
                pre_restart_store_ref: store_ref.clone(),
                post_restart_store_ref: store_ref,
                committed_records_verified: 42,
                independent_readback_host: decl.hosts[0].physical_host.clone(),
            }
        }
        CapabilityFamilyId::PostEffectUncertaintyNixosVm | CapabilityFamilyId::PostEffectUncertaintyCrossHost => {
            FamilyEvidencePayload::PostEffectUncertainty {
                external_observer_host: decl.hosts[1].physical_host.clone(),
                effect_observed_ref: ref_of("external-effect-side-effect"),
                classified_uncertain: true,
                silent_replays: 0,
            }
        }
        CapabilityFamilyId::FrameAndFencingNixosVm | CapabilityFamilyId::RemoteFrameCrossHost => {
            FamilyEvidencePayload::TransportFrameAndFencing {
                sender_endpoint: decl.hosts[0].endpoint(),
                receiver_endpoint: decl.hosts[1].endpoint(),
                transport_path: backend.into(),
                authenticated_frames_verified: 64,
                wrong_peer_denied: true,
                stale_generation_denied: true,
                clean_teardown_verified: true,
            }
        }
        CapabilityFamilyId::RestoreCurrentAdmissionNixosVm => {
            let adm_ref = ref_of("current-world-admission");
            FamilyEvidencePayload::WorldRestoreCurrentAdmission {
                pre_restart_admission_ref: adm_ref.clone(),
                restored_admission_ref: adm_ref,
                stale_admission_denied: true,
                deterministic_continuation_verified: true,
            }
        }
        CapabilityFamilyId::QuorumLossAndRecoveryNixosVm | CapabilityFamilyId::QuorumLossAndRecoveryCrossHost => {
            let (input, run_files) = build_dynamic_run(
                decl,
                "dynamic-single-member-disk-loss",
                "run-disk-loss-1",
                DynamicRunKind::SingleMemberDiskLoss,
                binding,
            );
            let assembled = {
                let mut rdr = reader_for(&run_files);
                crate::testbed::dynamic_evidence::assemble_dynamic_bundle(&input, decl, &mut rdr)
                    .expect("assemble dynamic bundle")
            };
            files = run_files;
            FamilyEvidencePayload::ControlPlaneRaftDynamic {
                dynamic_bundle: assembled.bundle,
            }
        }
    };
    let placement_readback = (family.environment() == Environment::CrossHost).then(|| valid_placement(decl));
    let controller_signature = crate::live_reliability::authority::sign_invocation(
        &controller_key(),
        &ref_of("family-scope"),
        &header,
        [44; 32],
        1,
    )
    .expect("sign family header");
    (
        FamilyEvidenceArtifact {
            header,
            placement_readback,
            payload,
            controller_signature,
        },
        files,
    )
}
