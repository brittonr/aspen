//! Root-crate integration test verifying ledger and catalog classification of canonical service
//! records (`molten_service_hardening_shell::registry`). The pure facade and parity tests live in
//! `crates/molten-service-hardening-shell/src/registry/tests/`.

#![cfg(test)]

fn test_ref(label: &str) -> String {
    crate::codec::content_ref_from_bytes(label.as_bytes())
}

fn manifest_input() -> crate::registry::UnitManifestInput {
    crate::registry::UnitManifestInput {
        service_id: "svc:web".to_string(),
        owner_authority_ref: test_ref("authority"),
        target_ref: test_ref("target"),
        dependencies: vec!["svc:db".to_string()],
        provided_assertion_refs: vec![test_ref("provided")],
        restart_policy_ref: test_ref("restart"),
        policy_refs: vec![test_ref("policy")],
        resource_refs: vec![test_ref("resource")],
        effect_profile_refs: vec![test_ref("effect")],
    }
}

#[test]
fn ledger_and_catalog_classify_service_records() {
    let dir = crate::watchdog_tests::labeled_temp_dir("molten", "service-catalog");
    let catalog_root = dir.join("registry");
    let ledger_root = dir.join("ledger");
    let manifest = crate::registry::unit_manifest_value(&manifest_input()).expect("manifest");
    let imported = crate::journal::import_artifact(&ledger_root, &manifest).expect("ledger import");
    assert_eq!(imported.artifact_kind, "service-manifest");
    let listed = crate::inventory::list(&catalog_root, Some(&ledger_root), &crate::inventory::ListInput {
        kind: Some("service-manifest".to_string()),
        visibility: crate::inventory::VisibilityInput::default(),
    })
    .expect("catalog list service manifest");
    assert_eq!(listed.items.len(), 1);
    let rendered = crate::codec::to_text(&listed.value).expect("render catalog result");
    assert!(rendered.contains("ledger-kind:service-manifest"));
    let kind = crate::codec::record("kind", vec![crate::codec::string("service-manifest")]);
    let request = crate::inventory_api::mcp_request_value("catalog.list", vec![kind]).expect("MCP request");
    let mcp =
        crate::inventory_api::call(&catalog_root, Some(&ledger_root), &request).expect("MCP list service manifest");
    assert_eq!(mcp.decision, "pass");
    assert!(
        crate::codec::to_text(&mcp.response_value)
            .expect("render MCP response")
            .contains("service-manifest")
    );
}
