//! Registry summaries, chunk-store status, filtered search, and semantic views.

use super::support::*;
use crate::catalog::*;

fn search_all(
    registry: &std::path::Path,
    filters: Vec<Filter>,
    visibility: VisibilityInput,
) -> crate::catalog::QueryResult {
    crate::catalog::search(registry, None, &SearchInput {
        root_refs: Vec::new(),
        include_dependencies: true,
        include_dependents: true,
        filters,
        visibility,
    })
    .expect("catalog search")
}

#[test]
fn summaries_include_registry_names_dependencies_and_ledger_classification() {
    let dir = temp_dir("catalog-summary");
    let registry = dir.join("registry");
    let ledger_root = dir.join("ledger");
    let schema_ref = test_ref("schema");
    let base = install_fixture(&registry, "schema", parse_text("<schema \"base\">"), &[], &[schema_ref]);
    let dependent =
        install_fixture(&registry, "doc", parse_text("<doc \"hello\">"), std::slice::from_ref(&base.artifact_ref), &[]);
    crate::artifacts::set_name_pointer(&registry, &crate::artifacts::SetNamePointerInput {
        pointer_kind: "name",
        name: "docs/main",
        artifact_ref: &dependent.artifact_ref,
        policy_refs: &[test_ref("policy")],
        evidence_refs: &[test_ref("evidence")],
    })
    .expect("set name");
    crate::ledger::import_artifact(&ledger_root, &dependent.artifact.value).expect("ledger import");
    let listed = crate::catalog::list(&registry, Some(&ledger_root), &ListInput {
        kind: Some("doc".to_string()),
        visibility: VisibilityInput::default(),
    })
    .expect("catalog list");
    assert_eq!(listed.items.len(), 1);
    let text = to_text(&listed.items[0]);
    assert!(["docs/main", "catalog-summary-v1"].iter().any(|needle| text.contains(needle)));
    assert!(text.contains(&base.artifact_ref));
    assert!(text.contains("ledger-kind:artifact-registry-artifact"));
}

#[test]
fn chunk_store_exposes_availability_dedup_and_pins() {
    let chunks = temp_dir("catalog-chunk-store").join("chunks");
    let first = crate::chunk_store::put_bytes(&chunks, "artifact", b"aaaabbbb", 4).expect("first chunk put");
    let second = crate::chunk_store::put_bytes(&chunks, "artifact", b"aaaacccc", 4).expect("second chunk put");
    crate::chunk_store::pin_manifest(&chunks, &first.manifest_ref).expect("pin manifest");
    crate::chunk_store::pin_chunk(&chunks, &first.chunk_refs[0]).expect("pin chunk");
    let visibility = VisibilityInput::default();
    let result = crate::catalog::chunk_store(&chunks, &ChunkStoreInput { visibility }).expect("catalog chunk store");
    assert_eq!(result.decision, "pass");
    let text = result.items.iter().map(to_text).collect::<String>();
    let needles = [
        "chunk-store-catalog-v1",
        "chunk-manifest-catalog-v1",
        "chunk-store:dedup",
        "chunk-store-pin:pinned",
        "chunk-store-availability:complete",
        second.manifest_ref.as_str(),
        first.chunk_refs[0].as_str(),
    ];
    for needle in needles {
        assert!(text.contains(needle), "missing {needle}");
    }
    let hidden = crate::catalog::chunk_store(&chunks, &ChunkStoreInput {
        visibility: VisibilityInput {
            hidden_refs: vec![first.chunk_refs[0].clone()],
            ..VisibilityInput::default()
        },
    })
    .expect("catalog chunk store with hidden chunk");
    let hidden_text = hidden.items.iter().map(to_text).collect::<String>();
    assert!(!hidden_text.contains(&first.chunk_refs[0]));
    assert!(hidden_text.contains("redaction"));
}

#[test]
fn search_filters_schema_dependency_receipt_decision_text_and_visibility() {
    let registry = temp_dir("catalog-search").join("registry");
    let schema_ref = test_ref("schema-search");
    let base =
        install_fixture(&registry, "schema", parse_text("<schema \"search\">"), &[], std::slice::from_ref(&schema_ref));
    let receipt_payload = record("rewrite-receipt-v1", vec![
        string("molten.rewrite.receipt.v1"),
        record("operation", vec![string("apply")]),
        record("decision", vec![string("pass")]),
        record("subject", vec![string(test_ref("subject"))]),
        record("refs", vec![sequence(Vec::new())]),
        record("diagnostics", vec![sequence(Vec::new())]),
        record("tool", vec![string("test")]),
        checks_value(&["canonical-receipt"]),
    ]);
    let receipt = install_fixture(&registry, "receipt", receipt_payload, std::slice::from_ref(&base.artifact_ref), &[]);
    let found = search_all(
        &registry,
        vec![
            Filter::ArtifactKind("receipt".to_string()),
            Filter::DependencyRef(base.artifact_ref.clone()),
            Filter::ReceiptDecision("pass".to_string()),
            Filter::Text("apply".to_string()),
        ],
        VisibilityInput::default(),
    );
    assert_eq!(found.items.len(), 1);
    let hidden = search_all(&registry, vec![Filter::Text("apply".to_string())], VisibilityInput {
        hidden_refs: vec![receipt.artifact_ref],
        ..VisibilityInput::default()
    });
    assert!(hidden.items.is_empty());
}

fn transcript_receipt(transcript_ref: &str) -> super::support::IoValue {
    record("transcript-run-receipt-v1", vec![
        string(crate::preserves_rail::TRANSCRIPT_RUN_RECEIPT_SCHEMA),
        record("operation", vec![string("run")]),
        record("decision", vec![string("pass")]),
        record("transcript", vec![string(transcript_ref)]),
        record("mode", vec![string("check")]),
        record("outcomes", vec![sequence(Vec::new())]),
        record("output", vec![record("none", Vec::new())]),
        record("refs", vec![sequence(vec![string(transcript_ref)])]),
        record("diagnostics", vec![sequence(Vec::new())]),
        record("outcome-values", vec![sequence(Vec::new())]),
        checks_value(&["canonical-run"]),
    ])
}

fn upgrade_receipt() -> super::support::IoValue {
    record("upgrade-receipt-v1", vec![
        string(crate::preserves_rail::UPGRADE_RECEIPT_SCHEMA),
        record("operation", vec![string("session-create")]),
        record("decision", vec![string("pass")]),
        record("session", vec![string("session-catalog")]),
        record("plan", vec![string(test_ref("plan"))]),
        record("task", vec![record("none", Vec::new())]),
        record("refs", vec![sequence(Vec::new())]),
        checks_value(&["canonical-receipt"]),
    ])
}

#[test]
fn semantic_search_covers_transcript_upgrade_and_receipt_views() {
    let registry = temp_dir("catalog-unison-views").join("registry");
    let transcript_artifact =
        install_fixture(&registry, "transcript-run-receipt", transcript_receipt(&test_ref("transcript")), &[], &[]);
    let upgrade_artifact = install_fixture(&registry, "upgrade-receipt", upgrade_receipt(), &[], &[]);
    let transcript =
        search_all(&registry, vec![Filter::TranscriptStatus("pass".to_string())], VisibilityInput::default());
    assert_eq!(transcript.items.len(), 1);
    assert!(to_text(&transcript.value).contains(&transcript_artifact.artifact_ref));
    let upgrade = search_all(&registry, vec![Filter::UpgradeStatus("pass".to_string())], VisibilityInput::default());
    assert_eq!(upgrade.items.len(), 1);
    assert!(to_text(&upgrade.value).contains(&upgrade_artifact.artifact_ref));
    let receipt_view = crate::catalog::receipts(&registry, None, &GraphInput {
        reference: transcript_artifact.artifact_ref,
        transitive: false,
        visibility: VisibilityInput::default(),
    })
    .expect("receipt view");
    assert!(!receipt_view.items.is_empty());
}
