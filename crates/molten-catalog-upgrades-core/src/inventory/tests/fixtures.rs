//! Inputs shared by the catalog kernel tests: the parity capture's fixed refs, visibilities,
//! filters and agent arguments, and an agent console run against empty stores.
//!
//! Parity refs were captured from the pre-extraction root API at commit `493563368`
//! (`src/parity_capture/catalog.rs` in the base checkout).

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `blake3:` followed by `hex`.
pub fn blake(hex: &str) -> String {
    format!("blake3:{hex}")
}

pub fn test_ref(label: &str) -> String {
    canonical_hash(&record("catalog-test-ref", vec![string(label)]))
}

pub fn full_visibility() -> VisibilityInput {
    VisibilityInput {
        policy_refs: vec![test_ref("policy")],
        capability_refs: vec![test_ref("capability")],
        hidden_refs: vec![test_ref("hidden")],
        redaction_profile_ref: Some(test_ref("redaction")),
    }
}

pub fn all_filters() -> Vec<Filter> {
    vec![
        Filter::Ref(test_ref("f-ref")),
        Filter::ArtifactKind("doc".to_string()),
        Filter::LedgerKind("ledger".to_string()),
        Filter::SchemaRef(test_ref("f-schema")),
        Filter::StructuralFingerprint(test_ref("f-fingerprint")),
        Filter::EffectRef(test_ref("f-effect")),
        Filter::PolicyRef(test_ref("f-policy")),
        Filter::CapabilityRef(test_ref("f-capability")),
        Filter::EvidenceRef(test_ref("f-evidence")),
        Filter::DependencyRef(test_ref("f-dependency")),
        Filter::DependentRef(test_ref("f-dependent")),
        Filter::ReceiptOperation("apply".to_string()),
        Filter::ReceiptDecision("pass".to_string()),
        Filter::TranscriptStatus("pass".to_string()),
        Filter::UpgradeStatus("planned".to_string()),
        Filter::Text("needle".to_string()),
    ]
}

pub fn arg(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> PackedValue {
    record(label.as_str(), vec![string(value)])
}

pub fn args(pairs: &[(&str, &str)]) -> Vec<PackedValue> {
    pairs
        .iter()
        .map(|(label, value)| arg(molten_preserves_core::view::FieldLabel(label), value))
        .collect()
}

/// The capture's `catalog.search` arguments: every filter kind, visibility, a root, and an
/// explicit dependency scope.
pub fn search_args() -> Vec<PackedValue> {
    let refs = [
        ("schema-ref", "f-schema"),
        ("structural-fingerprint", "f-fp"),
        ("effect-ref", "f-effect"),
        ("policy-ref", "f-policy"),
        ("capability-ref", "f-capability"),
        ("evidence-ref", "f-evidence"),
        ("dependency-ref", "f-dependency"),
        ("dependent-ref", "f-dependent"),
    ];
    let mut values = vec![
        arg(molten_preserves_core::view::FieldLabel("ref"), &test_ref("f-ref")),
        arg(molten_preserves_core::view::FieldLabel("kind"), "doc"),
        arg(molten_preserves_core::view::FieldLabel("ledger-kind"), "ledger"),
    ];
    values.extend(
        refs.iter()
            .map(|(label, name)| arg(molten_preserves_core::view::FieldLabel(label), &test_ref(name))),
    );
    values.extend(args(&[
        ("receipt-operation", "apply"),
        ("receipt-decision", "pass"),
        ("transcript-status", "pass"),
        ("upgrade-status", "planned"),
        ("text", "needle"),
    ]));
    values.push(arg(molten_preserves_core::view::FieldLabel("hidden-ref"), &test_ref("hidden")));
    values.push(arg(molten_preserves_core::view::FieldLabel("redaction-profile-ref"), &test_ref("redaction")));
    values.push(arg(molten_preserves_core::view::FieldLabel("root"), &test_ref("root")));
    values.push(record("include-dependencies", vec![molten_preserves_core::build::false_value()]));
    assert_eq!(refs.len(), 8);
    assert!(values.len() >= refs.len() + 12);
    values
}

/// What the shell answers for `routed` over an empty registry, ledger, and missing chunk root.
fn empty_answer(routed: console::Route) -> Result<console::Answer> {
    use console::*;
    let empty = |operation: &str, query: Result<PackedValue>| {
        crate::inventory::finish_query(operation, &query?, Vec::new(), Vec::new()).map(console::Answer::from)
    };
    match routed {
        Route::List(input) => empty("list", crate::inventory::list_query(&input)),
        Route::Search(input) => empty("search", crate::inventory::search_query(&input)),
        Route::ShortId(input) => crate::inventory::resolve_short_id(&input, Vec::new()).map(console::Answer::from),
        Route::Dependents(input) => {
            assert!(!input.reference.is_empty());
            let operation = SubjectOperation::Dependents {
                transitive: input.transitive,
            };
            empty("dependents", crate::inventory::subject_query(operation, &input.reference, &input.visibility))
        }
        Route::Receipts(input) => {
            assert!(!input.reference.is_empty());
            empty(
                "receipts",
                crate::inventory::subject_query(SubjectOperation::Receipts, &input.reference, &input.visibility),
            )
        }
        Route::ChunkStore(_) => Err(crate::failure::KernelError::invalid_harness(
            "catalog MCP chunk-store tool requires a chunk store root supplied by the caller",
        )),
        other => panic!("route {other:?} needs registry state"),
    }
}

/// The agent call of `request_value` against empty stores, as the shell runs it.
pub fn empty_call(request_value: &PackedValue) -> console::Call {
    let request = console::parse_mcp_request(request_value).expect("parse request");
    if !console::is_read_only(&request.tool) {
        return console::refuse(request).expect("refused call");
    }
    match console::route(&request, "release-snapshot").and_then(empty_answer) {
        Ok(answer) => console::answer(request, &answer).expect("answered call"),
        Err(error) => console::fail(request, error.failure_text()).expect("failed call"),
    }
}
