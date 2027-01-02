use super::super::*;

#[test]
fn release_snapshots_verify_channels_are_non_authority_and_catalog_surfaces_caveats() {
    // r[verify molten.release_snapshots.namespace_snapshot_artifacts]
    // r[verify molten.release_snapshots.closure_integrity]
    // r[verify molten.release_snapshots.channel_view_non_authority]
    // r[verify molten.release_snapshots.evidence_caveats]
    let root = temp_dir("release-snapshot-pass");
    let base = install_artifact(
        &root,
        &test_input(InstallFixture {
            kind: "schema",
            label: "release-base",
            dependency_refs: &[],
        }),
    )
    .expect("base artifact");
    let app = install_artifact(
        &root,
        &test_input(InstallFixture {
            kind: "steel",
            label: "release-app",
            dependency_refs: std::slice::from_ref(&base.artifact_ref),
        }),
    )
    .expect("app artifact");
    let draft = release_snapshot_draft(ReleaseDraftSpec {
        namespace_scope: "internal/pilot",
        snapshot_id: "snapshot-2026-07-09",
        artifact_refs: &[base.artifact_ref, app.artifact_ref],
    });
    let installed = install_release_snapshot(&root, &ReleaseSnapshotInstallInput {
        snapshot: draft.clone(),
        installer_ref: test_ref("release-installer"),
        capability_refs: vec![test_ref("release-install-capability")],
    })
    .expect("install release snapshot");
    let verified = verify_release_snapshot(&root, &ReleaseSnapshotVerifyInput {
        snapshot_ref: installed.artifact_ref.clone(),
        required_caveats: vec!["pilot-scope".to_string()],
    })
    .expect("verify release snapshot");
    assert_eq!(verified.decision, "pass");
    let hidden_caveat = verify_release_snapshot(&root, &ReleaseSnapshotVerifyInput {
        snapshot_ref: installed.artifact_ref.clone(),
        required_caveats: vec!["missing-promotion-caveat".to_string()],
    })
    .expect("verify hidden caveat denial");
    assert_eq!(hidden_caveat.decision, "deny");
    assert!(
        hidden_caveat
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.contains("required caveat not rendered"))
    );

    let channel = set_release_channel(&root, &ReleaseChannelUpdateInput {
        channel: "release/stable".to_string(),
        snapshot_ref: installed.artifact_ref.clone(),
        policy_refs: vec![test_ref("release-channel-policy")],
        capability_refs: vec![test_ref("release-channel-capability")],
        evidence_refs: vec![verified.receipt_ref.clone()],
    })
    .expect("channel update");
    let unauthorized = set_release_channel(&root, &ReleaseChannelUpdateInput {
        channel: "release/stable".to_string(),
        snapshot_ref: installed.artifact_ref.clone(),
        policy_refs: vec![test_ref("release-channel-policy")],
        capability_refs: Vec::new(),
        evidence_refs: vec![verified.receipt_ref.clone()],
    })
    .expect_err("channel update without capability denies");
    assert!(unauthorized.to_string().contains("capability refs"));

    assert_channel_admission_requires_evidence(ChannelAdmissionRefs {
        channel_pointer_ref: channel.pointer.pointer_ref,
        verified_receipt_ref: verified.receipt_ref,
    });
}
