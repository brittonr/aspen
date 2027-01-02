//! Octet evidence, baseline and gate labels against the parity capture.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::inventory::tests::fixtures::*;
use crate::inventory::tests::probes::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn baseline() -> PackedValue {
    record("octet-warning-baseline-v1", vec![
        string(OCTET_WARNING_BASELINE_SCHEMA),
        record("scope", vec![string("workspace")]),
        record("created-at", vec![string("2026-05-31T00:00:00Z")]),
        record("expires-at", vec![string("2026-06-30T00:00:00Z")]),
        record("octet-config-hash", vec![string("b3:config")]),
        record("octet-profile-hash", vec![string("b3:profile")]),
        record("toolchain", vec![string("rustc-test")]),
        record("source-snapshot", vec![string(test_ref("source-snapshot"))]),
        record("finding-keys", vec![sequence(vec![string("k1"), string("k2")])]),
        record("critical-finding-keys", vec![sequence(vec![string("k1")])]),
        record("allowed-profiles", vec![sequence(vec![string("quarantine-ci")])]),
        record("burn-down", vec![
            record("total", vec![u64_value(2)]),
            record("target-next", vec![u64_value(1)]),
            record("deadline", vec![string("2026-06-30T00:00:00Z")]),
        ]),
        record("review-refs", vec![sequence(vec![string(test_ref("octet-review"))])]),
        checks(&["baseline-findings-keyed"]),
    ])
}

fn baseline_receipt() -> PackedValue {
    let review_refs = sequence(vec![string(test_ref("review-a")), string(test_ref("review-b"))]);
    record("octet-baseline-receipt-v1", vec![
        string("s"),
        record("decision", vec![string("pass")]),
        string("a"),
        string("b"),
        items("new-findings", 1),
        items("removed-findings", 2),
        items("unchanged-findings", 3),
        items("critical-unreviewed", 0),
        record("review-refs", vec![review_refs]),
        string("c"),
        string("d"),
        string("e"),
    ])
}

fn review_manifest(profile: PackedValue) -> PackedValue {
    let expires = if profile.as_str().is_some() {
        "2026-07-02"
    } else {
        "2026-07-01"
    };
    record("octet-review-manifest-v1", vec![
        string("s"),
        profile,
        record("expires-at", vec![string(expires)]),
        items("finding-keys", 4),
        string("a"),
        string("b"),
    ])
}

const GATE_COUNTS: [&str; 6] = ["findings", "warnings", "errors", "notes", "critical", "other"];

#[test]
fn evidence_labels_match_capture() {
    let findings = record("octet-structured-findings-v1", vec![
        string("s"),
        string("a"),
        string("b"),
        string("c"),
        counts(&["total", "parsed", "unkeyed", "critical"]),
        string("d"),
        string("e"),
    ]);
    assert_labels(crate::inventory::octet_evidence_labels, &findings, LabelPin {
        value_hex: "61f5ea8cc492698f13af92b642735c11615c6affc4994d7fa2df7e27c8dfcb18",
        labels: "octet-structured-findings:summary-index|octet-findings-total:1|octet-findings-parsed:2|\
         octet-findings-unkeyed:3|octet-findings-critical:4",
    });
    let fingerprint = record("octet-fingerprint-evidence-v1", vec![
        string("s"),
        string("a"),
        string("b"),
        items("source-paths", 3),
        record("object-count", vec![u64_value(9)]),
        record("pure-cache-blocked", vec![u64_value(2)]),
        string("e"),
    ]);
    assert_labels(crate::inventory::octet_evidence_labels, &fingerprint, LabelPin {
        value_hex: "d07d8eb16407a994861e7a2b254437d6d974c5be4f338def344ffc5a057d081f",
        labels: "octet-fingerprint-evidence:object-corpus|octet-fingerprint-source-paths:3|\
         octet-fingerprint-object-count:9|octet-fingerprint-pure-cache-blocked:2",
    });
}

#[test]
fn baseline_labels_match_capture() {
    assert_labels(crate::inventory::octet_baseline_labels, &baseline(), LabelPin {
        value_hex: "01755913194280e818c6f808f8ddaeedfd1c3f6448a2e0f37a57617ffed52813",
        labels: "octet-baseline:warning-quarantine|octet-baseline-findings:2|octet-baseline-critical:1|\
         octet-baseline-expires-at:2026-06-30T00:00:00Z|octet-baseline-burn-down-total:2|\
         octet-baseline-burn-down-target-next:1|octet-baseline-burn-down-deadline:2026-06-30T00:00:00Z|\
         octet-review-ref:blake3:dfd99fef8885e120b893fb9e3483158f01c054747e5c1445e2610f77f0703dd6",
    });
    assert_labels(crate::inventory::octet_baseline_labels, &baseline_receipt(), LabelPin {
        value_hex: "d51a163fe60bf16408e4528c42d948c5fd506d0306cd5ba483b5e3fdbfb55ec4",
        labels: "octet-baseline-receipt:quarantine-check|octet-baseline-decision:pass|octet-baseline-new-findings:1|\
         octet-baseline-removed-findings:2|octet-baseline-unchanged-findings:3|\
         octet-baseline-critical-unreviewed:0|\
         octet-review-ref:blake3:308b7faad92ddbceaccb6ebdc16debadf0fb596683d14155cc1f204f1520ae0b|\
         octet-review-ref:blake3:9c955223280a21f35d38c86613989eeca60e317337589a539f561ca489e88f4d",
    });
    assert_labels(
        crate::inventory::octet_baseline_labels,
        &review_manifest(record("profile", vec![string("strict")])),
        LabelPin {
            value_hex: "a671182a755b553839e7bef0a0b9ff94e4bca14b4381b714120a7c289e9dfda5",
            labels: "octet-review-manifest:critical-finding-review|octet-review-profile:strict|\
                     octet-review-expires-at:2026-07-01|octet-review-finding-count:4",
        },
    );
}

#[test]
fn malformed_review_manifest_is_denied_not_labelled() {
    let manifest = review_manifest(string("strict"));
    assert_eq!(
        molten_preserves_core::build::canonical_hash(&manifest),
        crate::inventory::tests::fixtures::blake("f9441bd160cf32a371c69cc17cfbf38d0ea6cafbb03e65e7ac808b975a4e0230")
    );
    let error = crate::inventory::octet_baseline_labels(&manifest).expect_err("bare profile");
    assert_eq!(error.to_string(), "expected <profile ...> with arity 1");
}

#[test]
fn gate_labels_match_capture() {
    let policy = record("octet-gate-policy-v1", vec![
        string("s"),
        record("profile", vec![string("strict")]),
        string("a"),
        items("required-artifacts", 2),
        string("b"),
        items("critical-lints", 5),
        string("c"),
        string("d"),
    ]);
    assert_labels(crate::inventory::octet_gate_labels, &policy, LabelPin {
        value_hex: "1e911b4f7b7290ad421e1f04c794dc73b2c53f710c7efcd9d8307997d89a9afe",
        labels: "octet-gate-policy:strict-source-gate|octet-gate-profile:strict|octet-gate-required-artifacts:2|\
         octet-gate-critical-lints:5",
    });
    let receipt = fields_with("octet-gate-receipt-v1", 15, vec![
        (1, record("decision", vec![string("deny")])),
        (12, counts(&GATE_COUNTS)),
    ]);
    assert_labels(crate::inventory::octet_gate_labels, &receipt, LabelPin {
        value_hex: "783a44885d101855df2059454a1b1b422d648e4b7c4cdb6bbc13ae71dcae1d46",
        labels: "octet-gate-receipt:strict-source-gate|octet-gate-decision:deny|octet-gate-findings:1|\
         octet-gate-warnings:2|octet-gate-errors:3|octet-gate-critical:5",
    });
}

#[test]
fn source_gate_labels_match_capture() {
    let requirement = fields_with("octet-source-gate-requirement-v1", 10, vec![
        (1, record("consumer", vec![string("upgrade-plan")])),
        (4, items("source-scope", 2)),
    ]);
    assert_labels(crate::inventory::octet_gate_labels, &requirement, LabelPin {
        value_hex: "3dfd103f73e91ac17edaa024b08cb04c4e8e5e3af408138bf06e91fd8ea9287b",
        labels: "octet-source-gate-requirement:downstream-consumer|octet-source-gate-consumer:upgrade-plan|\
         octet-source-gate-scope-paths:2",
    });
    let validation = fields_with("octet-source-gate-validation-v1", 13, vec![
        (1, record("decision", vec![string("pass")])),
        (10, counts(&GATE_COUNTS)),
    ]);
    assert_labels(crate::inventory::octet_gate_labels, &validation, LabelPin {
        value_hex: "a6090deb3d29e29c32135bfce3250155e5f36cec78cca61f78d89c140587f4ef",
        labels: "octet-source-gate-validation:strict-receipt-content|octet-source-gate-decision:pass|\
         octet-source-gate-findings:1|octet-source-gate-critical:5",
    });
    assert_eq!(crate::inventory::octet_gate_labels(&baseline()), Ok(None));
}
