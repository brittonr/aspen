use super::*;

/// A channel pointer alone is not admission authority; release evidence, policy, provenance, source
/// gate, authority, and resource refs admit it.
pub(super) fn assert_channel_admission_requires_evidence(refs: ChannelAdmissionRefs) {
    let channel_only = release_channel_admission_receipt(&ReleaseChannelAdmissionInput {
        channel_pointer_ref: refs.channel_pointer_ref.clone(),
        release_evidence_refs: Vec::new(),
        policy_refs: Vec::new(),
        provenance_refs: Vec::new(),
        source_gate_refs: Vec::new(),
        authority_refs: Vec::new(),
        resource_refs: Vec::new(),
    })
    .expect("channel-only admission receipt");
    assert_eq!(channel_only.decision, "deny");
    assert!(channel_only.diagnostics.iter().any(|diagnostic| diagnostic.contains("non-authority")));
    let admitted = release_channel_admission_receipt(&ReleaseChannelAdmissionInput {
        channel_pointer_ref: refs.channel_pointer_ref,
        release_evidence_refs: vec![refs.verified_receipt_ref],
        policy_refs: vec![test_ref("admission-policy")],
        provenance_refs: vec![test_ref("admission-provenance")],
        source_gate_refs: vec![test_ref("admission-source-gate")],
        authority_refs: vec![test_ref("admission-authority")],
        resource_refs: vec![test_ref("admission-resource")],
    })
    .expect("fully evidenced admission receipt");
    assert_eq!(admitted.decision, "pass");
}

#[test]
pub(super) fn release_snapshot_verification_denies_missing_tampered_and_stale_evidence() {
    // r[verify molten.release_snapshots.validation]
    let root = temp_dir("release-snapshot-deny");
    let base = install_artifact(
        &root,
        &test_input(InstallFixture {
            kind: "schema",
            label: "deny-base",
            dependency_refs: &[],
        }),
    )
    .expect("base artifact");
    let app = install_artifact(
        &root,
        &test_input(InstallFixture {
            kind: "steel",
            label: "deny-app",
            dependency_refs: std::slice::from_ref(&base.artifact_ref),
        }),
    )
    .expect("app artifact");
    let draft = release_snapshot_draft(ReleaseDraftSpec {
        namespace_scope: "internal/pilot",
        snapshot_id: "snapshot-deny",
        artifact_refs: &[base.artifact_ref.clone(), app.artifact_ref.clone()],
    });
    let mut bad_input = release_snapshot_value_input(&root, &draft).expect("valid snapshot input");
    bad_input.artifact_refs = vec![app.artifact_ref.clone()];
    bad_input.stale_evidence_refs = vec![test_ref("stale-evidence")];
    let bad_payload = release_snapshot_value(&bad_input).expect("bad snapshot payload");
    let bad_install = install_artifact(&root, &ArtifactInstallInput {
        kind: RELEASE_SNAPSHOT_ARTIFACT_KIND.to_string(),
        payload: bad_payload,
        schema_refs: Vec::new(),
        dependency_refs: bad_input.artifact_refs.clone(),
        effect_manifest_ref: None,
        policy_refs: bad_input.policy_refs.clone(),
        evidence_refs: release_snapshot_install_evidence_refs(&bad_input).expect("bad evidence refs"),
        installer_ref: test_ref("bad-release-installer"),
        capability_refs: vec![test_ref("bad-release-capability")],
    })
    .expect("install malformed snapshot");
    let denied = verify_release_snapshot(&root, &ReleaseSnapshotVerifyInput {
        snapshot_ref: bad_install.artifact_ref,
        required_caveats: vec!["pilot-scope".to_string()],
    })
    .expect("verify malformed snapshot");
    assert_eq!(denied.decision, "deny");
    assert!(denied.diagnostics.iter().any(|diagnostic| diagnostic.contains("snapshot omitted closure member")));
    assert!(denied.diagnostics.iter().any(|diagnostic| diagnostic.contains("stale evidence")));

    assert_tampered_member_denied();
}

/// A snapshot whose member bytes were overwritten in the artifact index is denied as tampered.
pub(super) fn assert_tampered_member_denied() {
    let tampered_root = temp_dir("release-snapshot-tampered");
    let tampered_base = install_artifact(
        &tampered_root,
        &test_input(InstallFixture {
            kind: "schema",
            label: "tamper-base",
            dependency_refs: &[],
        }),
    )
    .expect("tampered base artifact");
    let tampered_app = install_artifact(
        &tampered_root,
        &test_input(InstallFixture {
            kind: "steel",
            label: "tamper-app",
            dependency_refs: std::slice::from_ref(&tampered_base.artifact_ref),
        }),
    )
    .expect("tampered app artifact");
    let tampered_draft = release_snapshot_draft(ReleaseDraftSpec {
        namespace_scope: "internal/pilot",
        snapshot_id: "snapshot-tampered",
        artifact_refs: &[tampered_base.artifact_ref.clone(), tampered_app.artifact_ref.clone()],
    });
    let tampered_snapshot = install_release_snapshot(&tampered_root, &ReleaseSnapshotInstallInput {
        snapshot: tampered_draft,
        installer_ref: test_ref("tamper-installer"),
        capability_refs: vec![test_ref("tamper-capability")],
    })
    .expect("install tampered fixture snapshot");
    let capability_root = CapabilityArtifactRoot::open(&tampered_root).expect("open tampered artifact capability root");
    let db = ensure_index_tables(&capability_root).expect("artifact db");
    let write_txn = db.begin_write().expect("write txn");
    {
        let mut artifacts = write_txn.open_table(INDEX_ARTIFACTS).expect("artifacts table");
        let app_bytes = canonical_bytes(&tampered_app.artifact.value).expect("app bytes");
        artifacts
            .insert(tampered_base.artifact_ref.as_str(), app_bytes.as_slice())
            .expect("tamper member bytes");
    }
    write_txn.commit().expect("commit tampered member");
    drop(db);
    let tampered = verify_release_snapshot(&tampered_root, &ReleaseSnapshotVerifyInput {
        snapshot_ref: tampered_snapshot.artifact_ref,
        required_caveats: vec!["pilot-scope".to_string()],
    })
    .expect("tampered member denial receipt");
    assert_eq!(tampered.decision, "deny");
    assert!(tampered.diagnostics.iter().any(|diagnostic| diagnostic.contains("tampered")));
}

#[test]
pub(super) fn large_payloads_use_chunk_refs_and_cleanup_diagnostics_see_pointers() {
    let root = temp_dir("artifact-large");
    let store = InMemoryArtifactChunkStore::default();
    let large = IoValue::new("x".repeat(INLINE_PAYLOAD_LIMIT + 512));
    let installed = install_artifact_with_chunk_store(
        &root,
        &ArtifactInstallInput {
            kind: "doc".to_string(),
            payload: large.clone(),
            schema_refs: vec![test_ref("schema")],
            dependency_refs: Vec::new(),
            effect_manifest_ref: None,
            policy_refs: vec![test_ref("policy")],
            evidence_refs: vec![test_ref("evidence")],
            installer_ref: test_ref("installer"),
            capability_refs: vec![test_ref("capability")],
        },
        &store,
    )
    .expect("install large");
    assert!(matches!(installed.artifact.payload, ArtifactPayloadRef::ContentRef { .. }));
    assert_eq!(read_payload_with_chunk_store(&root, &installed.artifact_ref, &store).expect("read payload"), large);
    set_name_pointer(&root, &SetNamePointerInput {
        pointer_kind: "alias",
        name: "docs/current",
        artifact_ref: &installed.artifact_ref,
        policy_refs: &[test_ref("policy")],
        evidence_refs: &[test_ref("evidence")],
    })
    .expect("alias");
    let diagnostics = reference_diagnostics(&root, &installed.artifact_ref).expect("diagnostics");
    assert!(diagnostics.iter().any(|diagnostic| diagnostic.contains("pointer")));
}

// Durable artifact installs cost about 2 s per case under parallel tests and up to 7 s when the CI
// builder is saturated (16 cases took 33 s; 6 cases took 44 s). Hegel's TooSlow window (10 valid
// cases in 30 s) is therefore load-dependent. The run is bounded explicitly instead: 6 derandomized
// cases with TooSlow suppressed.
#[hegel::test(
    test_cases = 6,
    derandomize = true,
    database = None,
    suppress_health_check = [hegel::HealthCheck::TooSlow]
)]
pub(super) fn hegel_artifact_closure_reverse_edges_and_no_name_identity(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_000_000));
    let root = temp_dir("artifact-hegel");
    let base_label = format!("base-{salt}");
    let middle_label = format!("middle-{salt}");
    let leaf_label = format!("leaf-{salt}");
    let base = install_artifact(
        &root,
        &test_input(InstallFixture {
            kind: "schema",
            label: &base_label,
            dependency_refs: &[],
        }),
    )
    .expect("base");
    let middle = install_artifact(
        &root,
        &test_input(InstallFixture {
            kind: "steel",
            label: &middle_label,
            dependency_refs: std::slice::from_ref(&base.artifact_ref),
        }),
    )
    .expect("middle");
    let leaf = install_artifact(
        &root,
        &test_input(InstallFixture {
            kind: "transcript",
            label: &leaf_label,
            dependency_refs: std::slice::from_ref(&middle.artifact_ref),
        }),
    )
    .expect("leaf");
    let closure_one = dependency_closure(&root, std::slice::from_ref(&leaf.artifact_ref)).expect("closure one");
    let closure_two = dependency_closure(&root, std::slice::from_ref(&leaf.artifact_ref)).expect("closure two");
    assert_eq!(closure_one.closure_hash, closure_two.closure_hash);
    assert!(closure_one.closure_refs.contains(&base.artifact_ref));
    let impact_base = impact_refs(&root, std::slice::from_ref(&base.artifact_ref)).expect("impact base");
    assert!(impact_base.contains(&middle.artifact_ref));
    assert!(impact_base.contains(&leaf.artifact_ref));
    let before_name = leaf.artifact_ref.clone();
    let pointer_name = format!("app/{salt}");
    set_name_pointer(&root, &SetNamePointerInput {
        pointer_kind: "name",
        name: &pointer_name,
        artifact_ref: &leaf.artifact_ref,
        policy_refs: &[test_ref("policy")],
        evidence_refs: &[test_ref("evidence")],
    })
    .expect("set name");
    let after_name = read_artifact(&root, &leaf.artifact_ref).expect("read after name").artifact_ref;
    assert_eq!(before_name, after_name);
}
