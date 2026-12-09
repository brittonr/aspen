//! Filter matching over summaries and their rendered public text, hidden-ref scans, and
//! visibility validation.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use crate::inventory::tests::fixtures::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn summary() -> Summary<()> {
    Summary {
        artifact_ref: test_ref("artifact"),
        artifact_kind: "doc".to_string(),
        payload_ref: test_ref("payload"),
        name_refs: Vec::new(),
        schema_refs: vec![test_ref("schema")],
        dependency_refs: vec![test_ref("dependency")],
        dependent_refs: vec![test_ref("dependent")],
        effect_manifest_ref: Some(test_ref("effect")),
        policy_refs: vec![test_ref("policy")],
        evidence_refs: Vec::new(),
        classifications: vec!["ledger-kind:upgrade-receipt".to_string()],
        visibility_decision: "visible".to_string(),
        value: (),
    }
}

fn matches(filter: Filter, text: &str) -> bool {
    crate::inventory::matches_filters(&summary(), &[filter], text)
}

#[test]
fn structured_filters_match_summary_fields() {
    let hits = [
        matches(Filter::Ref(test_ref("artifact")), ""),
        matches(Filter::ArtifactKind("doc".to_string()), ""),
        matches(Filter::LedgerKind("upgrade-receipt".to_string()), ""),
        matches(Filter::SchemaRef(test_ref("schema")), ""),
        matches(Filter::EffectRef(test_ref("effect")), ""),
        matches(Filter::PolicyRef(test_ref("policy")), ""),
        matches(Filter::DependencyRef(test_ref("dependency")), ""),
        matches(Filter::DependentRef(test_ref("dependent")), ""),
    ];
    assert_eq!(hits, [true; 8]);
    let misses = [
        matches(Filter::ArtifactKind("schema".to_string()), ""),
        matches(Filter::LedgerKind("upgrade".to_string()), ""),
        matches(Filter::DependencyRef(test_ref("dependent")), ""),
        matches(Filter::EvidenceRef(test_ref("evidence")), ""),
    ];
    assert_eq!(misses, [false; 4]);
}

#[test]
fn text_filters_match_rendered_public_text() {
    let text =
        "<operation \"apply\"> <decision pass> transcript-status:pass upgrade-status:planned receipt-decision:deny";
    let hits = [
        matches(Filter::ReceiptOperation("apply".to_string()), text),
        matches(Filter::ReceiptDecision("pass".to_string()), text),
        matches(Filter::ReceiptDecision("deny".to_string()), text),
        matches(Filter::TranscriptStatus("pass".to_string()), text),
        matches(Filter::UpgradeStatus("planned".to_string()), text),
        matches(Filter::Text("apply".to_string()), text),
        matches(Filter::EvidenceRef(test_ref("evidence")), &test_ref("evidence")),
    ];
    assert_eq!(hits, [true; 7]);
    let misses = [
        matches(Filter::ReceiptOperation("rollback".to_string()), text),
        matches(Filter::Text(String::new()), text),
        matches(Filter::CapabilityRef(test_ref("capability")), text),
    ];
    assert_eq!(misses, [false; 3]);
}

#[test]
fn every_filter_must_match() {
    let filters = [
        Filter::ArtifactKind("doc".to_string()),
        Filter::Text("absent".to_string()),
    ];
    assert!(!crate::inventory::matches_filters(&summary(), &filters, "present"));
    assert!(crate::inventory::matches_filters(&summary(), &[], ""));
}

#[test]
fn hidden_refs_are_found_in_rendered_text() {
    let visibility = VisibilityInput {
        hidden_refs: vec![test_ref("hidden")],
        ..VisibilityInput::default()
    };
    let text = format!("<receipt {}>", test_ref("hidden"));
    let found = (
        crate::inventory::mentions_hidden_ref(&text, &visibility),
        crate::inventory::mentions_hidden_ref("<receipt>", &visibility),
    );
    assert_eq!(found, (true, false));
}

#[test]
fn visibility_refs_must_be_canonical() {
    let visibility = VisibilityInput {
        redaction_profile_ref: Some("profile".to_string()),
        ..VisibilityInput::default()
    };
    let error = crate::inventory::validate_visibility(&visibility).expect_err("non-canonical profile");
    assert_eq!(
        error.to_string(),
        "catalog redaction profile ref must be a canonical content ref, got profile: invalid harness artifact: \
         content ref must start with blake3:, got profile"
    );
    assert_eq!(crate::inventory::validate_visibility(&VisibilityInput::default()), Ok(()));
}
