pub fn build_family_artifact(
    family: crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId,
    decl: &crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration,
    binding: &str,
) -> (
    crate::testbed::dynamic_evidence::family_model::FamilyEvidenceArtifact,
    super::super::fixtures::Files,
) {
    let backend = super::backend_for(decl.execution_rail);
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
        selection_ref: super::super::fixtures::ref_of(&format!("selection:{}", family.as_str())),
        evidence_kind: family.expected_evidence_kind(),
        producer_id: format!("native-producer:{}", family.as_str()),
    };
    let (payload, files) = build_family_payload(family, decl, PayloadContext { binding, backend });
    let placement_readback = (family.environment() == crate::capability_qualification::Environment::CrossHost)
        .then(|| super::super::fixtures::valid_placement(decl));
    let controller_signature = crate::live_reliability::authority::sign_invocation(
        &super::super::fixtures::controller_key(),
        &super::super::fixtures::ref_of("family-scope"),
        &header,
        [44; 32],
        1,
    )
    .expect("sign family header");
    debug_assert_eq!(header.family_id, family.as_str());
    debug_assert_eq!(header.binding_ref, binding);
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

fn build_raft_family_payload(
    decl: &crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration,
    binding: &str,
) -> (crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload, super::super::fixtures::Files) {
    let (input, run_files) = super::build_dynamic_run(decl, super::RunRequest {
        class: "dynamic-single-member-disk-loss",
        run_id: "run-disk-loss-1",
        run_kind: crate::testbed::dynamic_evidence::classes::DynamicRunKind::SingleMemberDiskLoss,
        binding,
    });
    let assembled = {
        let mut rdr = super::super::fixtures::reader_for(&run_files);
        crate::testbed::dynamic_evidence::assemble_dynamic_bundle(&input, decl, &mut rdr)
            .expect("assemble dynamic bundle")
    };
    (
        crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload::ControlPlaneRaftDynamic {
            dynamic_bundle: assembled.bundle,
        },
        run_files,
    )
}

#[derive(Clone, Copy)]
struct PayloadContext<'a> {
    binding: &'a str,
    backend: &'a str,
}

fn build_family_payload(
    family: crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId,
    decl: &crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration,
    ctx: PayloadContext<'_>,
) -> (crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload, super::super::fixtures::Files) {
    let (binding, backend) = (ctx.binding, ctx.backend);
    debug_assert!(!binding.is_empty());
    debug_assert!(!backend.is_empty());
    let payload = match family {
        crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::DurableRestartNixosVm
        | crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::DurableRestartCrossHost => {
            let store_ref = super::super::fixtures::ref_of("redb-durable-store-post-restart");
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
                effect_observed_ref: super::super::fixtures::ref_of("external-effect-side-effect"),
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
            let adm_ref = super::super::fixtures::ref_of("current-world-admission");
            crate::testbed::dynamic_evidence::family_model::FamilyEvidencePayload::WorldRestoreCurrentAdmission {
                pre_restart_admission_ref: adm_ref.clone(),
                restored_admission_ref: adm_ref,
                stale_admission_denied: true,
                deterministic_continuation_verified: true,
            }
        }
        crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::QuorumLossAndRecoveryNixosVm
        | crate::testbed::dynamic_evidence::family_model::CapabilityFamilyId::QuorumLossAndRecoveryCrossHost => {
            return build_raft_family_payload(decl, binding);
        }
    };
    (payload, super::super::fixtures::Files::new())
}
