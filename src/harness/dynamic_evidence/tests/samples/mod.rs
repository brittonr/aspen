mod packs;

pub use self::packs::build_family_artifact;

struct RunSpec<'a> {
    decl: &'a crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration,
    run_id: &'a str,
    run_kind: crate::testbed::dynamic_evidence::classes::DynamicRunKind,
    binding: &'a str,
    backend: &'static str,
}

fn backend_for(rail: crate::testbed::dynamic_evidence::declaration::ExecutionRail) -> &'static str {
    match rail {
        crate::testbed::dynamic_evidence::declaration::ExecutionRail::MultiHostLan => "direct-lan",
        crate::testbed::dynamic_evidence::declaration::ExecutionRail::HermeticNixosVm => "nixos-vm-vlan",
    }
}

#[derive(Clone, Copy)]
pub struct RunRequest<'a> {
    pub class: &'a str,
    pub run_id: &'a str,
    pub run_kind: crate::testbed::dynamic_evidence::classes::DynamicRunKind,
    pub binding: &'a str,
}

pub fn build_dynamic_run(
    decl: &crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration,
    request: RunRequest<'_>,
) -> (crate::testbed::dynamic_evidence::bundle::DynamicInput, super::fixtures::Files) {
    let spec = RunSpec {
        decl,
        run_id: request.run_id,
        run_kind: request.run_kind,
        binding: request.binding,
        backend: backend_for(decl.execution_rail),
    };
    let mut files = super::fixtures::Files::new();
    write_selection_and_summary(&spec, &mut files);
    write_member_readiness(&spec, &mut files);
    write_controller_action(&spec, &mut files);
    write_kind_proofs(&spec, &mut files);

    let artifacts = files
        .keys()
        .map(|path| crate::live_reliability::campaign::bundle::Locator {
            role: path.strip_prefix(&format!("{}/", request.run_id)).unwrap_or(path).replace('/', ":"),
            path: path.clone(),
        })
        .collect();
    let input = crate::testbed::dynamic_evidence::bundle::DynamicInput {
        schema: crate::testbed::dynamic_evidence::classes::DYNAMIC_BUNDLE_INPUT_SCHEMA.into(),
        profile_version: crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION.into(),
        class: request.class.into(),
        environment: decl.environment.clone(),
        aspen_rev: super::fixtures::REV.into(),
        binding_ref: request.binding.into(),
        declaration_ref: decl.declaration_ref.clone(),
        entries: vec![crate::testbed::dynamic_evidence::bundle::DynamicRun {
            run_id: request.run_id.into(),
            artifacts,
        }],
    };
    debug_assert_eq!(input.entries.len(), 1);
    debug_assert_eq!(input.entries[0].artifacts.len(), files.len());
    (input, files)
}

fn write_selection_and_summary(spec: &RunSpec<'_>, files: &mut super::fixtures::Files) {
    let selection = crate::testbed::dynamic_evidence::content::DynamicRunSelection {
        schema: crate::testbed::dynamic_evidence::classes::DYNAMIC_SELECTION_SCHEMA.into(),
        run_id: spec.run_id.into(),
        environment: spec.decl.environment.clone(),
        aspen_rev: super::fixtures::REV.into(),
        source_binding_ref: spec.binding.into(),
        profile_version: crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION.into(),
        execution_rail: spec.decl.execution_rail.as_str().into(),
        network_backend: spec.backend.into(),
        run_kind: spec.run_kind,
        hosts: spec
            .decl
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
        reconfiguration_sequence: spec.decl.membership.reconfiguration_sequence.clone(),
        controller_client_public_key: None,
    };
    let selection_bytes = serde_json::to_vec_pretty(&selection).expect("selection json");
    let selection_ref = crate::live_reliability::campaign::digest(&selection_bytes);
    files.insert(
        format!("{}/{}", spec.run_id, crate::testbed::dynamic_evidence::content::SELECTION_FILE),
        selection_bytes,
    );

    let summary = crate::testbed::dynamic_evidence::content::DynamicRunSummary {
        schema: crate::testbed::dynamic_evidence::classes::DYNAMIC_SUMMARY_SCHEMA.into(),
        run_id: spec.run_id.into(),
        environment: spec.decl.environment.clone(),
        aspen_rev: super::fixtures::REV.into(),
        mode: "live".into(),
        profile_version: crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION.into(),
        source_binding_ref: spec.binding.into(),
        classification: crate::testbed::dynamic_evidence::content::BOUNDED_LIVE_VALID.into(),
        selection_ref,
        run_kind: spec.run_kind,
        execution_rail: spec.decl.execution_rail.as_str().into(),
        network_backend: spec.backend.into(),
        soak_gap_ms: Some(120),
        max_soak_gap_ms: Some(1_000),
    };
    files.insert(
        format!("{}/{}", spec.run_id, crate::testbed::dynamic_evidence::content::SUMMARY_FILE),
        serde_json::to_vec_pretty(&summary).expect("summary json"),
    );
    debug_assert!(!spec.run_id.is_empty());
    debug_assert!(files.len() >= 2);
}

fn write_member_readiness(spec: &RunSpec<'_>, files: &mut super::fixtures::Files) {
    for (idx, host) in spec.decl.hosts.iter().enumerate() {
        let host_idx = u8::try_from(idx).expect("host index");
        let challenge = crate::live_reliability::authority::Challenge {
            nonce: [host_idx.saturating_add(1); 32],
            node_id: host.node_id.clone(),
            endpoint: host.endpoint(),
            source_binding_ref: spec.binding.into(),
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
            &super::fixtures::member_key(host_idx),
            challenge.clone(),
            state,
        );
        let readiness = crate::testbed::dynamic_evidence::content::DynamicMemberReadiness {
            node_id: host.node_id.clone(),
            endpoint: host.endpoint(),
            source_binding_ref: spec.binding.into(),
            startup_ref: challenge.startup_ref,
            health_ref: challenge.health_ref,
            signed_probe,
        };
        const MAX_FIXTURE_FILES: usize = 128;
        if files.len() < MAX_FIXTURE_FILES {
            files.insert(
                format!("{}/readiness/{}.json", spec.run_id, host.member),
                serde_json::to_vec_pretty(&readiness).expect("readiness json"),
            );
        }
    }
}

fn write_controller_action(spec: &RunSpec<'_>, files: &mut super::fixtures::Files) {
    let action_payload = crate::testbed::dynamic_evidence::content::DynamicControllerActionPayload {
        run_id: spec.run_id.into(),
        environment: spec.decl.environment.clone(),
        source_binding_ref: spec.binding.into(),
        run_kind: spec.run_kind,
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
        format!("{}/{}", spec.run_id, crate::testbed::dynamic_evidence::content::CONTROLLER_ACTION_FILE),
        serde_json::to_vec_pretty(&crate::testbed::dynamic_evidence::content::DynamicControllerAction {
            payload: action_payload,
            authorization,
        })
        .expect("controller action"),
    );
    debug_assert!(!spec.run_id.is_empty());
    debug_assert!(!files.is_empty());
}

fn write_kind_proofs(spec: &RunSpec<'_>, files: &mut super::fixtures::Files) {
    debug_assert!(!spec.run_id.is_empty());
    debug_assert!(spec.decl.hosts.len() >= 4);
    if spec.decl.placement_readback.required {
        files.insert(
            format!("{}/{}", spec.run_id, crate::testbed::dynamic_evidence::content::PLACEMENT_FILE),
            serde_json::to_vec_pretty(&super::fixtures::valid_placement(spec.decl)).expect("placement"),
        );
    }
    if spec.run_kind == crate::testbed::dynamic_evidence::classes::DynamicRunKind::SingleMemberDiskLoss {
        let proof = crate::testbed::dynamic_evidence::content::DiskLossRebuildProof {
            wiped_member: spec.decl.hosts[3].member.clone(),
            wiped_raft_store_empty: true,
            preserved_identity_and_keys: true,
            fence_term: 7,
            max_reported_term: 5,
            caught_up_commit_term: 8,
            trigger_mechanism: "single-member-disk-loss".into(),
        };
        files.insert(
            format!("{}/{}", spec.run_id, crate::testbed::dynamic_evidence::content::DISK_LOSS_FILE),
            serde_json::to_vec_pretty(&proof).expect("disk loss"),
        );
    }
    if spec.run_kind == crate::testbed::dynamic_evidence::classes::DynamicRunKind::DynamicReconfiguration343 {
        let proof = crate::testbed::dynamic_evidence::content::ReconfigurationProof {
            observed_sequence: vec![3, 4, 3],
            added_voter: spec.decl.hosts[3].member.clone(),
            removed_voter: spec.decl.hosts[0].member.clone(),
            single_server_step_only: true,
            zero_safety_violations: true,
            committed_writes_linearizable: 240,
        };
        files.insert(
            format!("{}/{}", spec.run_id, crate::testbed::dynamic_evidence::content::RECONFIG_FILE),
            serde_json::to_vec_pretty(&proof).expect("reconfig"),
        );
    }
}
