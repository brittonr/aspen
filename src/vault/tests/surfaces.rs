//! Secret records on the catalog, catalog MCP, and ledger surfaces.

use super::*;

#[test]
fn catalog_and_mcp_render_redaction_markers_without_plaintext() {
    let root = crate::test_support::process_workspace("secrets-catalog").expect("catalog workspace");
    let registry = root.join("registry");
    let artifact = crate::objects::install_artifact(&registry, &crate::objects::ArtifactInstallInput {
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
    let viewed = crate::inventory::view(&registry, None, &crate::inventory::ViewInput {
        reference: artifact.artifact_ref.clone(),
        include_payload: true,
        redacted: true,
        visibility: crate::inventory::VisibilityInput::default(),
    })
    .expect("view");
    let rendered = crate::codec::to_text(&viewed.value).expect("view text");
    assert!(rendered.contains("redaction-marker-v1"));
    assert!(!rendered.contains("do-not-render"));
    let request = crate::inventory_api::mcp_request_value("catalog.view", vec![
        crate::codec::record("reference", vec![crate::codec::string(&artifact.artifact_ref)]),
        crate::codec::record("payload", vec![crate::codec::bool_value(true)]),
    ])
    .expect("mcp request");
    let response = crate::inventory_api::call(&registry, None, &request).expect("mcp call");
    let response_text = crate::codec::to_text(&response.response_value).expect("response");
    assert!(response_text.contains("redaction-marker-v1"));
    assert!(!response_text.contains("do-not-render"));
}

#[test]
fn ledger_catalog_and_mcp_classify_confidentiality_artifacts() {
    let retention_root = crate::test_support::process_workspace("secrets-retention").expect("retention workspace");
    let run = run_secrets_fixture(retention_root.as_ref()).expect("fixture");
    let kinds = [
        crate::journal::artifact_kind(&shell(&run.secret.value)),
        crate::journal::artifact_kind(&shell(&run.encrypted.value)),
        crate::journal::artifact_kind(&shell(&run.marker.value)),
        crate::journal::artifact_kind(&shell(&run.transform.value)),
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
    crate::journal::import_artifact(&ledger_root, &shell(&run.secret.value)).expect("import");
    let list = crate::inventory::list(&registry, Some(&ledger_root), &crate::inventory::ListInput {
        kind: Some("secret-ref".to_string()),
        visibility: crate::inventory::VisibilityInput::default(),
    })
    .expect("list");
    assert_eq!(list.items.len(), 1);
    let reference = crate::codec::record("reference", vec![crate::codec::string(&run.secret.secret_ref)]);
    let request = crate::inventory_api::mcp_request_value("catalog.view", vec![reference]).expect("mcp request");
    let response = crate::inventory_api::call(&registry, Some(&ledger_root), &request).expect("mcp call");
    assert_eq!(response.decision, "pass");
}
