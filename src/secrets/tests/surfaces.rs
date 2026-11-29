//! Secret records on the catalog, catalog MCP, and ledger surfaces.

use super::*;

#[test]
fn catalog_and_mcp_render_redaction_markers_without_plaintext() {
    let root = crate::test_support::process_workspace("secrets-catalog").expect("catalog workspace");
    let registry = root.join("registry");
    let artifact = crate::artifacts::install_artifact(&registry, &crate::artifacts::ArtifactInstallInput {
        kind: "doc".to_string(),
        payload: text("<doc <credential \"do-not-render\">>"),
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: Vec::new(),
        evidence_refs: Vec::new(),
        installer_ref: fixture_ref("catalog-installer"),
        capability_refs: vec![fixture_ref("catalog-capability")],
    })
    .expect("install");
    let viewed = crate::catalog::view(&registry, None, &crate::catalog::ViewInput {
        reference: artifact.artifact_ref.clone(),
        include_payload: true,
        redacted: true,
        visibility: crate::catalog::VisibilityInput::default(),
    })
    .expect("view");
    let rendered = crate::preserves_rail::to_text(&viewed.value).expect("view text");
    assert!(rendered.contains("redaction-marker-v1"));
    assert!(!rendered.contains("do-not-render"));
    let request = crate::catalog_mcp::mcp_request_value("catalog.view", vec![
        crate::preserves_rail::record("reference", vec![crate::preserves_rail::string(&artifact.artifact_ref)]),
        crate::preserves_rail::record("payload", vec![crate::preserves_rail::bool_value(true)]),
    ])
    .expect("mcp request");
    let response = crate::catalog_mcp::call(&registry, None, &request).expect("mcp call");
    let response_text = crate::preserves_rail::to_text(&response.response_value).expect("response");
    assert!(response_text.contains("redaction-marker-v1"));
    assert!(!response_text.contains("do-not-render"));
}

#[test]
fn ledger_catalog_and_mcp_classify_confidentiality_artifacts() {
    let retention_root = crate::test_support::process_workspace("secrets-retention").expect("retention workspace");
    let run = run_secrets_fixture(retention_root.as_ref()).expect("fixture");
    let kinds = [
        crate::ledger::artifact_kind(&shell(&run.secret.value)),
        crate::ledger::artifact_kind(&shell(&run.encrypted.value)),
        crate::ledger::artifact_kind(&shell(&run.marker.value)),
        crate::ledger::artifact_kind(&shell(&run.transform.value)),
    ];
    assert_eq!(kinds, [
        "secret-ref",
        "encrypted-ref",
        "redaction-marker",
        "redaction-transform-receipt"
    ]);
    let root = crate::test_support::process_workspace("secrets-ledger").expect("ledger workspace");
    let registry = root.join("registry");
    let ledger_root = root.join("ledger");
    std::fs::create_dir_all(&registry).expect("registry");
    crate::ledger::import_artifact(&ledger_root, &shell(&run.secret.value)).expect("import");
    let list = crate::catalog::list(&registry, Some(&ledger_root), &crate::catalog::ListInput {
        kind: Some("secret-ref".to_string()),
        visibility: crate::catalog::VisibilityInput::default(),
    })
    .expect("list");
    assert_eq!(list.items.len(), 1);
    let reference =
        crate::preserves_rail::record("reference", vec![crate::preserves_rail::string(&run.secret.secret_ref)]);
    let request = crate::catalog_mcp::mcp_request_value("catalog.view", vec![reference]).expect("mcp request");
    let response = crate::catalog_mcp::call(&registry, Some(&ledger_root), &request).expect("mcp call");
    assert_eq!(response.decision, "pass");
}
