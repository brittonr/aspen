//! Read-only tools over a real registry: catalog-bound receipts, chunk-store status, named
//! search tools, impact, and provenance.

use super::support::*;

#[test]
fn readonly_list_view_search_match_catalog_core_and_bind_receipts() {
    let registry = temp_dir("catalog-mcp-readonly");
    let base = install_fixture(&registry, "schema", parse_text("<schema \"mcp\">"), &[], &[]);
    let doc_deps = std::slice::from_ref(&base.artifact_ref);
    let doc = install_fixture(&registry, "doc", parse_text("<doc \"visible\">"), doc_deps, &[]);
    let search = request("catalog.search", vec![
        arg(ArgLabel("kind"), "doc"),
        arg(ArgLabel("dependency-ref"), &base.artifact_ref),
        arg(ArgLabel("text"), "visible"),
    ]);
    let searched = call(&registry, None, &search);
    assert_eq!((searched.decision.as_str(), searched.catalog_receipt_ref.is_some()), ("pass", true));
    assert!(to_text(&searched.response_value).contains(&doc.artifact_ref));
    let receipt = crate::inventory_api::parse_mcp_receipt(&searched.receipt_value).expect("mcp receipt");
    assert_eq!(receipt.tool, "catalog.search");
}

#[test]
fn chunk_store_tool_exposes_readonly_status_when_chunk_root_supplied() {
    let registry = temp_dir("catalog-mcp-chunk-registry");
    let chunks = temp_dir("catalog-mcp-chunks");
    let put = crate::blocks::put_bytes(&chunks, "artifact", b"aaaabbbb", 4).expect("chunk put");
    crate::blocks::pin_manifest(&chunks, &put.manifest_ref).expect("pin manifest");
    let chunk_request = request("catalog.chunk_store", Vec::new());
    let status = crate::inventory_api::call_with_chunk_store(&registry, None, Some(&chunks), &chunk_request)
        .expect("chunk MCP call");
    assert_eq!((status.decision.as_str(), status.catalog_receipt_ref.is_some()), ("pass", true));
    let response_text = to_text(&status.response_value);
    for needle in [
        "chunk-store-catalog-v1",
        put.manifest_ref.as_str(),
        "chunk-store-pin:pinned",
    ] {
        assert!(response_text.contains(needle), "missing {needle}");
    }
    let without_root = call(&registry, None, &chunk_request);
    assert_eq!(without_root.decision, "deny");
    assert!(to_text(&without_root.response_value).contains("requires a chunk store root"));
}

#[test]
fn unison_named_tools_search_schema_effect_and_receipts() {
    let registry = temp_dir("catalog-mcp-unison-tools");
    let (schema_ref, effect_ref) = (test_ref("schema-ref"), test_ref("effect-ref"));
    let base = install_fixture(&registry, "schema", parse_text("<schema \"alias\">"), &[], &[]);
    let doc = crate::objects::install_artifact(&registry, &crate::objects::ArtifactInstallInput {
        kind: "doc".to_string(),
        payload: parse_text("<doc \"alias-visible\">"),
        schema_refs: vec![schema_ref.clone()],
        dependency_refs: vec![base.artifact_ref.clone()],
        effect_manifest_ref: Some(effect_ref.clone()),
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
        installer_ref: test_ref("installer"),
        capability_refs: vec![test_ref("capability")],
    })
    .expect("install doc");
    let response = |tool: &str, label: &'static str, value: &str| {
        to_text(&call(&registry, None, &request(tool, vec![arg(ArgLabel(label), value)])).response_value)
    };
    assert!(response("search_by_schema", "schema-ref", &schema_ref).contains(&doc.artifact_ref));
    assert!(response("search_by_effect", "effect-ref", &effect_ref).contains(&doc.artifact_ref));
    assert!(response("list_dependencies", "reference", &doc.artifact_ref).contains(&base.artifact_ref));
    assert!(response("view_receipts", "reference", &doc.artifact_ref).contains("artifact-receipt-v1"));
    let short = call(
        &registry,
        None,
        &request("short_id_resolve", vec![arg(ArgLabel("prefix"), &doc.artifact_ref[7..19])]),
    );
    assert_eq!(short.decision, "pass");
}

#[test]
fn impact_query_tool_links_refs_redacts_hidden_and_denies_unison_compat_mutation() {
    // r[verify molten.catalog.unison_discovery_validation]
    let registry = temp_dir("catalog-mcp-impact");
    let base = install_fixture(&registry, "schema", parse_text("<schema \"impact\">"), &[], &[]);
    let doc_deps = std::slice::from_ref(&base.artifact_ref);
    let doc = install_fixture(&registry, "doc", parse_text("<doc \"impact-doc\">"), doc_deps, &[]);
    let transitive = record("transitive", vec![crate::codec::true_value()]);
    let impact = call(
        &registry,
        None,
        &request("impact_query", vec![arg(ArgLabel("reference"), &base.artifact_ref), transitive]),
    );
    assert_eq!(impact.decision, "pass");
    let impact_text = to_text(&impact.response_value);
    assert!(impact_text.contains("impact-query"));
    assert!(impact_text.contains(&doc.artifact_ref));
    let impact_receipt = crate::inventory_api::parse_mcp_receipt(&impact.receipt_value).expect("impact MCP receipt");
    assert!(impact_receipt.catalog_receipt_ref.is_some());
    let hidden_args = vec![
        arg(ArgLabel("reference"), &base.artifact_ref),
        arg(ArgLabel("hidden-ref"), &doc.artifact_ref),
    ];
    let hidden_text = to_text(&call(&registry, None, &request("impact_query", hidden_args)).response_value);
    assert!(!hidden_text.contains(&doc.artifact_ref));
    assert!(hidden_text.contains("redacted"));
    let denied = call(&registry, None, &request("ucm.update_alias", vec![arg(ArgLabel("name"), "docs/main")]));
    assert_eq!(denied.decision, "deny");
    let denied_text = to_text(&denied.receipt_value);
    assert!(denied_text.contains("mutating-tools-denied"));
    assert!(denied_text.contains("read-only-tool"));
}

#[test]
fn provenance_named_tools_search_trust_state_and_decision() {
    let root = temp_dir("catalog-mcp-provenance");
    let (registry, ledger_root) = (root.join("registry"), root.join("ledger"));
    let artifact_ref = test_ref("provenance-artifact");
    let provenance_record = crate::lineage_meta::synthetic_reviewed_record(&artifact_ref).expect("record");
    let evaluation = crate::lineage_meta::evaluate(&crate::lineage_meta::EvaluationInput {
        operation: "install",
        profile: "node-control",
        artifact_ref: &artifact_ref,
        provenance_values: std::slice::from_ref(&provenance_record),
        build_verification_values: &[],
        prior_diagnostics: &[],
    })
    .expect("evaluate provenance");
    crate::journal::import_artifact(&ledger_root, &provenance_record).expect("import provenance record");
    crate::journal::import_artifact(&ledger_root, &evaluation.receipt_value).expect("import provenance receipt");
    let listed = call(
        &registry,
        Some(&ledger_root),
        &request("list_provenance", vec![arg(ArgLabel("trust-state"), "reviewed")]),
    );
    assert_eq!(listed.decision, "pass");
    assert!(to_text(&listed.response_value).contains("provenance:record"));
    let searched = call(
        &registry,
        Some(&ledger_root),
        &request("search_provenance", vec![arg(ArgLabel("decision"), "pass")]),
    );
    assert_eq!(searched.decision, "pass");
    assert!(to_text(&searched.response_value).contains("provenance:receipt"));
}
