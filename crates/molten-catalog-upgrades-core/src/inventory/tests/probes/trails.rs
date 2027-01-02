//! Replay, provenance receipt, upgrade receipt, and retention labels against the parity capture,
//! with rollup and index layouts and malformed-shape denials.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;
use molten_retention_core::holds::reach::*;
use molten_retention_core::holds::standing::*;

use crate::inventory::tests::fixtures::*;
use crate::inventory::tests::probes::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn field(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> PackedValue {
    record(label.as_str(), vec![string(value)])
}

fn count(label: &str, value: u64) -> PackedValue {
    record(label, vec![u64_value(value)])
}

fn divergence_counts() -> PackedValue {
    record("divergence-counts", vec![sequence(vec![record("divergence-count", vec![
        string("none"),
        u64_value(1),
    ])])])
}

#[test]
fn replay_verify_and_divergence_labels_match_capture() {
    let verify = record("deterministic-replay-verify-v1", vec![
        string(DETERMINISTIC_REPLAY_VERIFY_SCHEMA),
        string("pass"),
        field(molten_preserves_core::view::FieldLabel("expected-report-ref"), &test_ref("expected-report")),
        field(molten_preserves_core::view::FieldLabel("actual-report-ref"), &test_ref("actual-report")),
        field(molten_preserves_core::view::FieldLabel("final-state-ref"), &test_ref("final-state")),
        field(molten_preserves_core::view::FieldLabel("divergence"), "none"),
        checks(&["report-replayed", "final-state-bound", "no-divergence"]),
    ]);
    assert_labels(crate::inventory::replay_labels, &verify, LabelPin {
        value_hex: "6d9953ac1d6393b31586b111ccca672df9fd104bb8d78d3873a6a95c6715fab6",
        labels: "deterministic-replay:verify|replay-decision:pass|receipt-decision:pass|replay-divergence:none|\
         replay-expected-report:blake3:c76c541e35763083dc79789261bbd1470f74bb9af26d79519c0911dd577c67b2|\
         replay-actual-report:blake3:18eb52893f7392fe50dfbcb4b19fcd6f3aa8c34e7c41e3eb7d5413c4dd9781b4|\
         replay-final-state:blake3:ca0441f768aa26cb7a494b0c41a4776bf42a21a0686047189ddd6e947809a538",
    });
    let divergence = record("deterministic-first-divergence-v1", vec![
        string(DETERMINISTIC_FIRST_DIVERGENCE_SCHEMA),
        field(molten_preserves_core::view::FieldLabel("kind"), "effect-response"),
        field(molten_preserves_core::view::FieldLabel("turn-id"), "turn:1"),
        field(molten_preserves_core::view::FieldLabel("actor-id"), "actor:helper"),
        field(molten_preserves_core::view::FieldLabel("log-position"), "0"),
        field(molten_preserves_core::view::FieldLabel("handler-profile-ref"), &test_ref("handler-profile")),
        field(molten_preserves_core::view::FieldLabel("expected-ref"), &test_ref("expected-effect")),
        field(molten_preserves_core::view::FieldLabel("actual-ref"), &test_ref("actual-effect")),
        sequence(vec![string("safe-canonical-refs-only")]),
    ]);
    assert_labels(crate::inventory::replay_labels, &divergence, LabelPin {
        value_hex: "9d536f63bbc7f0a56636bb70bd08180285fb642d4d114c7c53b1467514457fa1",
        labels: "deterministic-replay:first-divergence|replay-divergence:effect-response|replay-actor:actor:helper|\
         replay-handler-profile:blake3:b02c525fa32f35d375b3ece5a50ddc78a6eee97f20af83f6f97929c6a6cad6ea|\
         replay-expected-ref:blake3:48065a4c20a0690b606f60d301ec31d33443e2f0c87d1b5548102bdd1eaed35e|\
         replay-actual-ref:blake3:e6df47127f8710491692704e0c970879b646f99e8257911d2f8003192a3755fe",
    });
}

#[test]
fn replay_fixture_labels_match_capture_and_wrong_schema_is_denied() {
    let names = [
        "expected-identity-ref",
        "actual-identity-ref",
        "expected-effect-log-ref",
        "actual-effect-log-ref",
    ];
    let more = [
        "expected-output-ref",
        "actual-output-ref",
        "expected-final-state-ref",
        "actual-final-state-ref",
    ];
    let values = ["ei", "ai", "ee", "ae", "eo", "ao", "ef", "af"];
    let mut overrides = vec![(0, string(DETERMINISTIC_REPLAY_VERIFY_SCHEMA)), (1, string("pass"))];
    overrides.extend(
        names
            .iter()
            .chain(&more)
            .zip(values)
            .enumerate()
            .map(|(index, (name, value))| (index + 2, field(molten_preserves_core::view::FieldLabel(name), value))),
    );
    overrides.push((10, field(molten_preserves_core::view::FieldLabel("divergence"), "none")));
    assert_labels(
        crate::inventory::replay_labels,
        &fields_with("deterministic-replay-verify-v1", 13, overrides),
        LabelPin {
            value_hex: "2fa3053e7d3430eed42721ba36923be2a53b98fba1c4835747addfec63e8bfa8",
            labels: "deterministic-replay:verify|replay-decision:pass|receipt-decision:pass|replay-divergence:none|\
                     replay-expected-identity:ei|replay-actual-identity:ai|replay-expected-effect-log:ee|\
                     replay-actual-effect-log:ae|replay-expected-output:eo|replay-actual-output:ao|\
                     replay-expected-final-state:ef|replay-actual-final-state:af",
        },
    );
    let wrong =
        record("deterministic-replay-verify-v1", ["wrong", "pass", "a", "b", "c", "d", "e"].map(string).to_vec());
    let error = crate::inventory::replay_labels(&wrong).expect_err("wrong schema");
    assert_eq!(
        error.to_string(),
        "unsupported deterministic replay verify schema wrong; expected molten.determinism.replay-verify.v1"
    );
}

#[test]
fn replay_rollups_and_indexes_label_both_layouts() {
    let identity = test_ref("identity");
    let head = |schema: &str| {
        vec![
            string(schema),
            field(molten_preserves_core::view::FieldLabel("decision"), "pass"),
            count("total-count", 1),
            count("pass-count", 1),
            count("deny-count", 0),
        ]
    };
    let mut rollup = head(DETERMINISTIC_REPLAY_ROLLUP_SCHEMA);
    rollup.extend([
        string("f5"),
        record("identity-refs", vec![refs_sequence(core::slice::from_ref(&identity))]),
        divergence_counts(),
    ]);
    rollup.extend(["f8", "f9", "f10"].map(string));
    let labels = crate::inventory::replay_labels(&record("deterministic-replay-rollup-v1", rollup)).expect("rollup");
    let expected = [
        "deterministic-replay:rollup".to_string(),
        "replay-rollup-decision:pass".to_string(),
        "replay-rollup-total:1".to_string(),
        "replay-rollup-pass:1".to_string(),
        "replay-rollup-deny:0".to_string(),
        format!("replay-identity-ref:{identity}"),
        format!("replay-rollup-identity:{identity}"),
        "replay-rollup-divergence:none".to_string(),
    ];
    assert_eq!(labels, Some(expected.to_vec()));
    let mut index = head(DETERMINISTIC_REPLAY_INDEX_SCHEMA);
    index.extend([count("raw-receipt-count", 1), count("rollup-count", 1)]);
    for (label, name) in [("receipt-refs", "receipt"), ("rollup-refs", "rollup")] {
        index.push(record(label, vec![refs_sequence(&[test_ref(name)])]));
    }
    index.extend([divergence_counts(), string("f10")]);
    for (label, name) in [("report-refs", "report"), ("final-state-refs", "final")] {
        index.push(record(label, vec![refs_sequence(&[test_ref(name)])]));
    }
    index.extend(["f13", "f14"].map(string));
    let labels = crate::inventory::replay_labels(&record("deterministic-replay-index-v1", index))
        .expect("index")
        .expect("labels");
    assert_eq!(
        (labels.len(), labels[8].as_str(), labels[12].clone()),
        (13, "replay-index-divergence:none", format!("replay-index-final-state:{}", test_ref("final")))
    );
}

#[test]
fn provenance_and_upgrade_receipt_labels_match_capture() {
    let provenance = record("provenance-receipt-v1", vec![
        string(PROVENANCE_RECEIPT_SCHEMA),
        field(molten_preserves_core::view::FieldLabel("decision"), "deny"),
        field(molten_preserves_core::view::FieldLabel("operation"), "install"),
        field(molten_preserves_core::view::FieldLabel("profile"), "node-control"),
        string("x"),
        field(molten_preserves_core::view::FieldLabel("trust-state"), "unknown"),
        string("y"),
        string("z"),
        string("w"),
    ]);
    assert_labels(crate::inventory::provenance_labels, &provenance, LabelPin {
        value_hex: "c47e3c04351f00024e8a5a3a606f15e1bf4e10b7c78145f7cfa007486404ab42",
        labels: "provenance:receipt|provenance-decision:deny|provenance-operation:install|provenance-profile:node-control|\
         provenance-trust-state:unknown|receipt-operation:install|receipt-decision:deny",
    });
    let upgrade = record("upgrade-receipt-v1", vec![
        string(UPGRADE_RECEIPT_SCHEMA),
        field(molten_preserves_core::view::FieldLabel("operation"), "session-create"),
        field(molten_preserves_core::view::FieldLabel("decision"), "pass"),
        field(molten_preserves_core::view::FieldLabel("session"), "session-catalog"),
        field(molten_preserves_core::view::FieldLabel("plan"), &test_ref("plan")),
        record("task", vec![record("none", Vec::new())]),
        record("refs", vec![sequence(Vec::new())]),
        checks(&["canonical-receipt"]),
    ]);
    assert_labels(crate::inventory::upgrade_labels, &upgrade, LabelPin {
        value_hex: "c12aaab8687ccaa40d89395943c501870421e60de138914998069fc244c473a3",
        labels: "upgrade:receipt|upgrade-status:pass|receipt-decision:pass",
    });
    assert_eq!(crate::inventory::provenance_labels(&upgrade), Ok(None));
}

#[test]
fn retention_labels_match_capture() {
    let profile = molten_retention_core::holds::standing::class_profile_value(&ClassProfileInput {
        class_name: molten_retention_core::vocab::CLASS_DURABLE_VALUE.to_string(),
        minimum_age_seconds: 0,
        maximum_age_seconds: None,
        deletion_authority_ref: test_ref("deletion-authority"),
        policy_refs: vec![test_ref("policy")],
        has_secret_redaction_hook: true,
        has_remote_gc_plan: false,
        can_compact: false,
    })
    .expect("class profile");
    assert_labels(crate::inventory::retention_artifact_labels, &profile, LabelPin {
        value_hex: "5c46f96b89d2b0342863ac5670a3b301a45063cd1d3652c470db01f43d229ef2",
        labels: "retention:class|retention-class:durable-value|retention-policies:1",
    });
    let index = molten_retention_core::holds::reach::reference_index_value(&ReferenceIndexInput {
        object_ref: test_ref("pinned-object"),
        object_kind: "chunk".to_string(),
        pin_refs: vec![test_ref("pin-a")],
        retained_refs: Vec::new(),
        tombstone_refs: Vec::new(),
        remote_refs: Vec::new(),
        is_complete: true,
    })
    .expect("reference index");
    assert_labels(crate::inventory::retention_artifact_labels, &index, LabelPin {
        value_hex: "5faa11b424155430575bec2303cd03136b138c64924eac893c35d0056527a611",
        labels: "retention:index|retention-object:blake3:55b0578b92875e93ad44c6bfba511c597505eefb78962122f071b122dc968fde|\
         retention-pins:1|retention-complete:true",
    });
    let unrelated = [
        crate::inventory::retention_plan_apply_labels(&index),
        crate::inventory::retention_execute_audit_labels(&index),
        crate::inventory::candidate_labels(&index),
        crate::inventory::retention_tail_labels(&index),
    ];
    assert_eq!(unrelated, [Ok(None), Ok(None), Ok(None), Ok(None)]);
}
