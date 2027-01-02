//! Query, result, receipt and chunk-store values against the parity capture, receipt parsing,
//! operator summaries, and filter and visibility denials.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::build::*;

use crate::inventory::tests::fixtures::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn empty_list(kind: Option<&str>, visibility: VisibilityInput) -> QueryResult {
    let input = ListInput {
        kind: kind.map(str::to_string),
        visibility,
    };
    let query = crate::inventory::list_query(&input).expect("list query");
    crate::inventory::finish_query("list", &query, Vec::new(), Vec::new()).expect("finish list")
}

fn refs(result: &QueryResult) -> (String, String, String) {
    (result.query_ref.clone(), result.result_ref.clone(), canonical_hash(&result.receipt_value))
}

struct PinnedTriple<'a> {
    query: &'a str,
    result: &'a str,
    receipt: &'a str,
}

fn pinned(triple: PinnedTriple<'_>) -> (String, String, String) {
    (blake(triple.query), blake(triple.result), blake(triple.receipt))
}

#[test]
fn empty_list_results_match_capture() {
    assert_eq!(
        refs(&empty_list(None, VisibilityInput::default())),
        pinned(PinnedTriple {
            query: "89a1355b6d5e257e3fabcf560c54397906d2354afb48c56d68e6f63fb53f838b",
            result: "f3359e20f37edc9f0ca540b7fea74d8f466869e646cb2ca4999b8c44d6a31225",
            receipt: "51852654130385f32a57a3f2a7e2dc22afe8b8e183365e60bba909b2a53c3491"
        })
    );
    assert_eq!(
        refs(&empty_list(Some("doc"), full_visibility())),
        pinned(PinnedTriple {
            query: "1c4848927db0065ca5412e49109fb692a120660f64cca24945226ae8a4c9b827",
            result: "287b2004223db5d678ba4abb8322c1f6d8b62607c0642e6d7f321f422a924a20",
            receipt: "aafcc4ff630e7bea678d981bcc743ecfdd59348b20ad76fbf9b3fd7bd95afcf3"
        })
    );
}

#[test]
fn search_with_every_filter_kind_matches_capture() {
    let query = crate::inventory::search_query(&SearchInput {
        root_refs: vec![test_ref("root")],
        include_dependencies: true,
        include_dependents: false,
        filters: all_filters(),
        visibility: full_visibility(),
    })
    .expect("search query");
    let result = crate::inventory::finish_query("search", &query, Vec::new(), Vec::new()).expect("finish search");
    assert_eq!(
        refs(&result),
        pinned(PinnedTriple {
            query: "d5259203442143dd1ea18e4398b6509f6696c9e2dbca6f4e74470885c7ba132f",
            result: "236f6bb195f1909257bc4478345b9b27722826519e3fa389da2323b5dcc7c95d",
            receipt: "cc0cff672117f4dd3c6a9c59f4c6b8dfdf3d03265d351fdd3651896352fcf102"
        })
    );
}

#[test]
fn query_denials_keep_the_shell_messages() {
    let bad_filter = crate::inventory::search_query(&SearchInput {
        root_refs: Vec::new(),
        include_dependencies: true,
        include_dependents: true,
        filters: vec![Filter::SchemaRef("not-a-ref".to_string())],
        visibility: VisibilityInput::default(),
    })
    .expect_err("filter ref denied");
    assert_eq!(
        bad_filter.failure_text(),
        "invalid harness artifact: catalog filter ref must be a canonical content ref, got not-a-ref: invalid \
         harness artifact: content ref must start with blake3:, got not-a-ref"
    );
    let empty_kind = crate::inventory::list_query(&ListInput {
        kind: Some(String::new()),
        visibility: VisibilityInput::default(),
    })
    .expect_err("empty kind denied");
    assert_eq!(empty_kind.failure_text(), "invalid harness artifact: catalog list kind must not be empty");
}

#[test]
fn empty_chunk_store_status_matches_capture() {
    let manifests: [String; 0] = [];
    let status = crate::inventory::chunk_store_status_value(&ChunkStoreStatusInput {
        manifest_refs: &manifests,
        total_chunk_refs: 0,
        unique_chunks: 0,
        available_chunks: 0,
        missing_chunks: 0,
        manifest_pins: 0,
        chunk_pins: 0,
        dedup_hits: 0,
    })
    .expect("status");
    let query = crate::inventory::chunk_store_query(&manifests, &full_visibility()).expect("chunk query");
    let result =
        crate::inventory::finish_query("chunk-store", &query, vec![status.clone()], Vec::new()).expect("finish");
    assert_eq!(canonical_hash(&status), blake("06e22f3e20cd14cef893e07da3bace452a7dfd8f6c101b9906c23522a5bc1096"));
    assert_eq!(
        refs(&result),
        pinned(PinnedTriple {
            query: "7ca44e72050d39716ad138eba6a1972d3e6a3bf18d08292df1e8ad29fb5e4c5c",
            result: "a90143e683b0813a11794befb3b5170f9fe08a05a457a803e36f46fe76d5089f",
            receipt: "8ccc26cb56179dc4441730d1ae240d9de21ea0b1ae32b31f5bf709aacb5bbc98"
        })
    );
    assert_eq!(
        crate::inventory::summary(&status).expect("chunk summary"),
        format!("chunk store catalog ref={}", canonical_hash(&status))
    );
}

#[test]
fn dedup_ratio_is_basis_points_of_total_refs() {
    assert_eq!(
        (
            records::stock::dedup_ratio_bps(DedupCounts {
                total_chunk_refs: 0,
                dedup_hits: 0
            }),
            records::stock::dedup_ratio_bps(DedupCounts {
                total_chunk_refs: 4,
                dedup_hits: 1
            })
        ),
        (Ok(0), Ok(2500))
    );
    let overflow = records::stock::dedup_ratio_bps(DedupCounts {
        total_chunk_refs: 1,
        dedup_hits: usize::MAX,
    })
    .expect_err("ratio overflow");
    assert_eq!(overflow.to_string(), "chunk catalog dedup ratio overflow");
}

#[test]
fn receipts_parse_and_summarize_as_the_shell_did() {
    let result = empty_list(None, VisibilityInput::default());
    let receipt = crate::inventory::parse_receipt(&result.receipt_value).expect("parse receipt");
    assert_eq!(
        (receipt.operation.as_str(), receipt.decision.as_str(), receipt.refs.clone()),
        ("list", "pass", vec![result.query_ref.clone(), result.result_ref.clone()])
    );
    assert_eq!(
        crate::inventory::summary(&result.receipt_value).expect("receipt summary"),
        format!(
            "catalog receipt operation=list decision=pass query={} result={}",
            result.query_ref, result.result_ref
        )
    );
    assert_eq!(
        crate::inventory::summary(&result.value).expect("result summary"),
        format!("catalog result ref={} items=0", result.result_ref)
    );
}

#[test]
fn summary_denies_other_artifacts_and_wrong_result_schemas() {
    let other = crate::inventory::summary(&record("doc", Vec::new())).expect_err("unsupported");
    assert_eq!(other.failure_text(), "invalid harness artifact: unsupported catalog artifact for show");
    let fields = ["wrong", "a", "b", "c", "d", "e"].map(string).to_vec();
    let wrong = crate::inventory::summary(&record("catalog-result-v1", fields)).expect_err("wrong schema");
    assert_eq!(wrong.to_string(), "unsupported catalog result schema wrong; expected molten.catalog.result.v1");
    let tampered = record("catalog-receipt-v1", vec![string("wrong"); 8]);
    assert!(crate::inventory::parse_receipt(&tampered).is_err());
}
