//! End-to-end parity of the shell over the kernel: refs captured from the pre-extraction root
//! API at commit `493563368` for the same fixtures (base `src/parity_capture/catalog.rs`).

use super::support::*;
use crate::inventory::*;

type Outcome = crate::failures::Result<crate::inventory::QueryResult>;

fn refs(outcome: Outcome) -> (String, String) {
    let result = outcome.expect("catalog query");
    (result.result_ref, canonical_hash(&result.receipt_value))
}

struct PinnedRefs<'a> {
    result: &'a str,
    receipt: &'a str,
}

fn pinned(refs: PinnedRefs<'_>) -> (String, String) {
    (format!("blake3:{}", refs.result), format!("blake3:{}", refs.receipt))
}

fn denial(outcome: Outcome) -> String {
    outcome.expect_err("catalog denial").to_string()
}

fn graph(reference: &str, transitive: bool, hidden_refs: Vec<String>) -> GraphInput {
    GraphInput {
        reference: reference.to_string(),
        transitive,
        visibility: VisibilityInput {
            hidden_refs,
            ..VisibilityInput::default()
        },
    }
}

#[derive(Clone, Copy)]
#[octet::sealed_enum]
enum ViewMode {
    Summary,
    RedactedPayload,
}

fn view_input(reference: &str, mode: ViewMode) -> ViewInput {
    let is_redacted_payload = matches!(mode, ViewMode::RedactedPayload);
    ViewInput {
        reference: reference.to_string(),
        include_payload: is_redacted_payload,
        redacted: is_redacted_payload,
        visibility: VisibilityInput::default(),
    }
}

#[test]
fn empty_registry_results_and_denials_match_capture() {
    let registry = temp_dir("catalog-parity-empty").join("registry");
    std::fs::create_dir_all(&registry).expect("registry");
    let list = crate::inventory::list(&registry, None, &ListInput {
        kind: None,
        visibility: VisibilityInput::default(),
    });
    let expected = pinned(PinnedRefs {
        result: "f3359e20f37edc9f0ca540b7fea74d8f466869e646cb2ca4999b8c44d6a31225",
        receipt: "51852654130385f32a57a3f2a7e2dc22afe8b8e183365e60bba909b2a53c3491",
    });
    assert_eq!(refs(list), expected);
    let missing = denial(crate::inventory::view(
        &registry,
        None,
        &view_input(&test_ref("missing"), ViewMode::RedactedPayload),
    ));
    assert_eq!(
        missing,
        "invalid harness artifact: catalog ref blake3:04df33141e286bf008ea6921df2d09c3abbb429339bd32020c15328e1e3d95a9 \
         not found in registry and no ledger was supplied"
    );
    let short = denial(crate::inventory::view(&registry, None, &view_input("abcdef0123", ViewMode::Summary)));
    assert_eq!(short, "invalid harness artifact: short id abcdef0123 did not resolve");
    let empty_prefix = crate::inventory::resolve_short_id(&registry, None, &ShortIdInput {
        prefix: String::new(),
        min_chars: 8,
        visibility: VisibilityInput::default(),
    });
    let message = empty_prefix.expect_err("empty prefix").to_string();
    assert_eq!(message, "invalid harness artifact: catalog short id prefix must not be empty");
}

/// The capture's registry (schema, doc, secret doc, rewrite receipt, name), a ledger holding the
/// doc, and a chunk store of two overlapping puts with pins.
struct Populated {
    registry: std::path::PathBuf,
    ledger: std::path::PathBuf,
    chunks: std::path::PathBuf,
    schema: String,
    doc: String,
    secret: String,
    rewrite: String,
    pinned_chunk: String,
}

fn rewrite_receipt(subject: &str) -> super::support::IoValue {
    record("rewrite-receipt-v1", vec![
        string("molten.rewrite.receipt.v1"),
        record("operation", vec![string("apply")]),
        record("decision", vec![string("pass")]),
        record("subject", vec![string(subject)]),
        record("refs", vec![sequence(Vec::new())]),
        record("diagnostics", vec![sequence(Vec::new())]),
        record("tool", vec![string("test")]),
        checks_value(&["canonical-receipt"]),
    ])
}

fn populated() -> Populated {
    let root = temp_dir("catalog-parity-populated");
    let registry = root.join("registry");
    let schema = install_fixture(&registry, "schema", parse_text("<schema \"base\">"), &[], &[test_ref("schema")]);
    let doc_deps = std::slice::from_ref(&schema.artifact_ref);
    let doc = install_fixture(&registry, "doc", parse_text("<doc \"hello\" needle>"), doc_deps, &[]);
    let secret = install_fixture(&registry, "doc", parse_text("<doc <secret \"do-not-render\">>"), &[], &[]);
    let rewrite_deps = std::slice::from_ref(&doc.artifact_ref);
    let rewrite = install_fixture(&registry, "receipt", rewrite_receipt(&doc.artifact_ref), rewrite_deps, &[]);
    crate::objects::set_name_pointer(&registry, &crate::objects::SetNamePointerInput {
        pointer_kind: "name",
        name: "docs/main",
        artifact_ref: &doc.artifact_ref,
        policy_refs: &[test_ref("policy")],
        evidence_refs: &[test_ref("evidence")],
    })
    .expect("name");
    let ledger = root.join("ledger");
    crate::journal::import_artifact(&ledger, &doc.artifact.value).expect("import doc");
    let chunks = root.join("chunks");
    let first = crate::blocks::put_bytes(&chunks, "artifact", b"aaaabbbb", 4).expect("put");
    crate::blocks::put_bytes(&chunks, "artifact", b"aaaacccc", 4).expect("put");
    crate::blocks::pin_manifest(&chunks, &first.manifest_ref).expect("pin manifest");
    crate::blocks::pin_chunk(&chunks, &first.chunk_refs[0]).expect("pin chunk");
    debug_assert!(!first.chunk_refs.is_empty());
    debug_assert!(!doc.artifact_ref.is_empty());
    Populated {
        registry,
        ledger,
        chunks,
        schema: schema.artifact_ref,
        doc: doc.artifact_ref,
        secret: secret.artifact_ref,
        rewrite: rewrite.artifact_ref,
        pinned_chunk: first.chunk_refs[0].clone(),
    }
}

fn search(fixture: &Populated, filters: Vec<Filter>) -> Outcome {
    crate::inventory::search(&fixture.registry, Some(&fixture.ledger), &SearchInput {
        root_refs: Vec::new(),
        include_dependencies: true,
        include_dependents: true,
        filters,
        visibility: VisibilityInput::default(),
    })
}

fn assert_registry_queries(fixture: &Populated) {
    let (registry, ledger) = (fixture.registry.as_path(), Some(fixture.ledger.as_path()));
    let listed = crate::inventory::list(registry, None, &ListInput {
        kind: None,
        visibility: VisibilityInput::default(),
    });
    let cases: [(Outcome, (&str, &str)); 7] = [
        (
            listed,
            (
                "814189d9aff4204d374cc37ab8ebed1bf5015e2235e9c11edd08296d4fe3122e",
                "6aec013c8be645198308abacc3cfb68cf3f56e0d4404b8838180b7f674d51aa2",
            ),
        ),
        (
            search(fixture, vec![
                Filter::ArtifactKind("receipt".to_string()),
                Filter::DependencyRef(fixture.doc.clone()),
                Filter::ReceiptDecision("pass".to_string()),
                Filter::ReceiptOperation("apply".to_string()),
            ]),
            (
                "64b1b3c45eb2aa28c36d41f242737b84018991a8a80df2a7d02ddb9a7c8ecb50",
                "a931527c3f2e2ae3ece2afee3e64a1065f4933f25d685f39a93bf6343f587669",
            ),
        ),
        (
            search(fixture, vec![Filter::Text("needle".to_string())]),
            (
                "af110759611bee903b73b3533c9274d5fc10ee67481f0d761da68f9f387ba9b8",
                "8de5f94db0ed3c59a87d43bdc0a0010ed7eb0c2b3064f3392b190ea6e212fe04",
            ),
        ),
        (
            crate::inventory::view(registry, ledger, &view_input(&fixture.secret, ViewMode::RedactedPayload)),
            (
                "948cc4edad2bebb3d1a7976080340c10b92bc0ddc5cd503c7d47c581800fc74c",
                "a613fb10f9907bfadae813bebd6a71d085c3c3f7ab322e8304b009d37215f6f5",
            ),
        ),
        (
            crate::inventory::dependencies(registry, ledger, &graph(&fixture.rewrite, true, Vec::new())),
            (
                "5f5594b540edb410700c146db484be3f949e3db41ec77326bd7a06267778c002",
                "815d6502217c6772749117e8e85b9951d32b160fe070f4c741e4e85085bcdea1",
            ),
        ),
        (
            crate::inventory::impact(registry, ledger, &graph(&fixture.schema, true, Vec::new())),
            (
                "64a31df2cb61013adedb2911f6da74607610a97853a080693b2702c12b128082",
                "48fb3bad0f178ffc5966a4c14add94e63a2f32ec43a21af5a75259d9d983f339",
            ),
        ),
        (
            crate::inventory::receipts(registry, ledger, &graph(&fixture.doc, false, Vec::new())),
            (
                "45e4b3227f727c06b0bfd37d6a820c656ed8c3cf9c4028af458589c4ef3ac4c3",
                "674de158c919b9b1435114659d9c86d20db3949de2b5a3fb82c24b58b60fa9ed",
            ),
        ),
    ];
    assert_eq!(cases.len(), 7);
    for (outcome, (result, receipt)) in cases {
        assert_eq!(refs(outcome), pinned(PinnedRefs { result, receipt }));
    }
}

fn assert_chunk_and_short_ids(fixture: &Populated) {
    let hidden = VisibilityInput {
        hidden_refs: vec![fixture.pinned_chunk.clone()],
        ..VisibilityInput::default()
    };
    let cases = [
        (
            VisibilityInput::default(),
            (
                "431ddee1c457761edc5692b803ff51c5507fc923cab006f3424dad0b46aab6c2",
                "985fbdaf3732e3899700dcd4c68b31ae313243a8bd349be5408f37bbf0b24aef",
            ),
        ),
        (
            hidden,
            (
                "15019175961ec662cf9fd6e77946b627e99f30b1156db9d35d05e60e6c9b7a5c",
                "f678cfc42e4d2a314ed3927f78dbc28750e2360cb4dbfeef1c6506c010bb50f6",
            ),
        ),
    ];
    for (visibility, (result, receipt)) in cases {
        let outcome = crate::inventory::chunk_store(&fixture.chunks, &ChunkStoreInput { visibility });
        assert_eq!(refs(outcome), pinned(PinnedRefs { result, receipt }));
    }
    let resolution = crate::inventory::resolve_short_id(&fixture.registry, Some(&fixture.ledger), &ShortIdInput {
        prefix: fixture.doc[7..19].to_string(),
        min_chars: 8,
        visibility: VisibilityInput::default(),
    })
    .expect("short id");
    assert_eq!(
        (canonical_hash(&resolution.value), canonical_hash(&resolution.receipt_value)),
        pinned(PinnedRefs {
            result: "cf67c2b6cdf9737512ff2ca76a18eedde827183cc9840f04e12eb4e2b57d1fc8",
            receipt: "4a5f943eafd8705bbf88c7ffd7d41a6f222b6090e21736d71480650c9048c76d",
        })
    );
}

#[test]
fn populated_registry_results_match_capture() {
    let fixture = populated();
    assert_registry_queries(&fixture);
    assert_chunk_and_short_ids(&fixture);
}
