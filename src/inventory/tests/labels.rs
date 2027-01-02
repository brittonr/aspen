//! End-to-end classification parity: a ledger of every kernel-labelled artifact kind the
//! capture built (Octet evidence, replay, provenance, upgrade, retention class/index and GC
//! chain) lists to the result the pre-extraction root produced at commit `493563368`.

use super::support::*;
use crate::inventory::*;

type IoValue = preserves::IOValue;
type Path = std::path::Path;

const GATE_COUNTS: [&str; 6] = ["findings", "warnings", "errors", "notes", "critical", "other"];

struct Label(&'static str);

fn field(label: Label, value: &str) -> IoValue {
    record(label.0, vec![string(value)])
}

fn counts(names: &[&'static str]) -> IoValue {
    record("counts", (1_u64..).zip(names).map(|(count, name)| record(name, vec![count_value(count)])).collect())
}

fn items(label: &'static str, count: usize) -> IoValue {
    record(label, vec![sequence(
        (0..count).map(|index| string(format!("item-{index}"))).collect(),
    )])
}

fn fields_with(label: &'static str, arity: usize, overrides: Vec<(usize, IoValue)>) -> IoValue {
    let mut fields = (0..arity).map(|index| string(format!("f{index}"))).collect::<Vec<_>>();
    for (index, value) in overrides {
        fields[index] = value;
    }
    record(label, fields)
}

fn octet_baseline() -> IoValue {
    record("octet-warning-baseline-v1", vec![
        string(crate::codec::OCTET_WARNING_BASELINE_SCHEMA),
        field(Label("scope"), "workspace"),
        field(Label("created-at"), "2026-05-31T00:00:00Z"),
        field(Label("expires-at"), "2026-06-30T00:00:00Z"),
        field(Label("octet-config-hash"), "b3:config"),
        field(Label("octet-profile-hash"), "b3:profile"),
        field(Label("toolchain"), "rustc-test"),
        field(Label("source-snapshot"), &test_ref("source-snapshot")),
        record("finding-keys", vec![sequence(vec![string("k1"), string("k2")])]),
        record("critical-finding-keys", vec![sequence(vec![string("k1")])]),
        record("allowed-profiles", vec![sequence(vec![string("quarantine-ci")])]),
        record("burn-down", vec![
            record("total", vec![count_value(2)]),
            record("target-next", vec![count_value(1)]),
            field(Label("deadline"), "2026-06-30T00:00:00Z"),
        ]),
        record("review-refs", vec![sequence(vec![string(test_ref("octet-review"))])]),
        checks_value(&["baseline-findings-keyed"]),
    ])
}

fn octet_review_manifest(profile: IoValue, expires: &str) -> IoValue {
    record("octet-review-manifest-v1", vec![
        string("s"),
        profile,
        field(Label("expires-at"), expires),
        items("finding-keys", 4),
        string("a"),
        string("b"),
    ])
}

fn octet_evidence() -> Vec<IoValue> {
    vec![
        fields_with("octet-structured-findings-v1", 7, vec![
            (0, string("s")),
            (1, string("a")),
            (2, string("b")),
            (3, string("c")),
            (4, counts(&["total", "parsed", "unkeyed", "critical"])),
            (5, string("d")),
            (6, string("e")),
        ]),
        fields_with("octet-fingerprint-evidence-v1", 7, vec![
            (0, string("s")),
            (1, string("a")),
            (2, string("b")),
            (3, items("source-paths", 3)),
            (4, record("object-count", vec![count_value(9)])),
            (5, record("pure-cache-blocked", vec![count_value(2)])),
            (6, string("e")),
        ]),
        record("octet-baseline-receipt-v1", vec![
            string("s"),
            field(Label("decision"), "pass"),
            string("a"),
            string("b"),
            items("new-findings", 1),
            items("removed-findings", 2),
            items("unchanged-findings", 3),
            items("critical-unreviewed", 0),
            record("review-refs", vec![sequence(vec![
                string(test_ref("review-a")),
                string(test_ref("review-b")),
            ])]),
            string("c"),
            string("d"),
            string("e"),
        ]),
        octet_review_manifest(field(Label("profile"), "strict"), "2026-07-01"),
        octet_review_manifest(string("strict"), "2026-07-02"),
        record("octet-gate-policy-v1", vec![
            string("s"),
            field(Label("profile"), "strict"),
            string("a"),
            items("required-artifacts", 2),
            string("b"),
            items("critical-lints", 5),
            string("c"),
            string("d"),
        ]),
        fields_with("octet-gate-receipt-v1", 15, vec![
            (1, field(Label("decision"), "deny")),
            (12, counts(&GATE_COUNTS)),
        ]),
        fields_with("octet-source-gate-requirement-v1", 10, vec![
            (1, field(Label("consumer"), "upgrade-plan")),
            (4, items("source-scope", 2)),
        ]),
        fields_with("octet-source-gate-validation-v1", 13, vec![
            (1, field(Label("decision"), "pass")),
            (10, counts(&GATE_COUNTS)),
        ]),
    ]
}

fn receipts_and_verifications() -> Vec<IoValue> {
    let refs = [
        "expected-identity-ref",
        "actual-identity-ref",
        "expected-effect-log-ref",
        "actual-effect-log-ref",
        "expected-output-ref",
        "actual-output-ref",
        "expected-final-state-ref",
        "actual-final-state-ref",
    ];
    let values = ["ei", "ai", "ee", "ae", "eo", "ao", "ef", "af"];
    debug_assert_eq!(refs.len(), values.len());
    let mut fixture = vec![
        (0, string(crate::codec::DETERMINISTIC_REPLAY_VERIFY_SCHEMA)),
        (1, string("pass")),
        (10, field(Label("divergence"), "none")),
    ];
    fixture.extend(
        refs.into_iter()
            .zip(values)
            .enumerate()
            .map(|(index, (label, value))| (index + 2, field(Label(label), value))),
    );
    debug_assert_eq!(fixture.len(), 11);
    vec![
        record("upgrade-receipt-v1", vec![
            string(crate::codec::UPGRADE_RECEIPT_SCHEMA),
            field(Label("operation"), "session-create"),
            field(Label("decision"), "pass"),
            field(Label("session"), "session-catalog"),
            field(Label("plan"), &test_ref("plan")),
            record("task", vec![record("none", Vec::new())]),
            record("refs", vec![sequence(Vec::new())]),
            checks_value(&["canonical-receipt"]),
        ]),
        record("provenance-receipt-v1", vec![
            string(crate::codec::PROVENANCE_RECEIPT_SCHEMA),
            field(Label("decision"), "deny"),
            field(Label("operation"), "install"),
            field(Label("profile"), "node-control"),
            string("x"),
            field(Label("trust-state"), "unknown"),
            string("y"),
            string("z"),
            string("w"),
        ]),
        record("deterministic-replay-verify-v1", ["wrong", "pass", "a", "b", "c", "d", "e"].map(string).to_vec()),
        fields_with("deterministic-replay-verify-v1", 13, fixture),
    ]
}

fn replay_chain() -> Vec<IoValue> {
    let verify = record("deterministic-replay-verify-v1", vec![
        string(crate::codec::DETERMINISTIC_REPLAY_VERIFY_SCHEMA),
        string("pass"),
        field(Label("expected-report-ref"), &test_ref("expected-report")),
        field(Label("actual-report-ref"), &test_ref("actual-report")),
        field(Label("final-state-ref"), &test_ref("final-state")),
        field(Label("divergence"), "none"),
        checks_value(&["report-replayed", "final-state-bound", "no-divergence"]),
    ]);
    let divergence = record("deterministic-first-divergence-v1", vec![
        string(crate::codec::DETERMINISTIC_FIRST_DIVERGENCE_SCHEMA),
        field(Label("kind"), "effect-response"),
        field(Label("turn-id"), "turn:1"),
        field(Label("actor-id"), "actor:helper"),
        field(Label("log-position"), "0"),
        field(Label("handler-profile-ref"), &test_ref("handler-profile")),
        field(Label("expected-ref"), &test_ref("expected-effect")),
        field(Label("actual-ref"), &test_ref("actual-effect")),
        sequence(vec![string("safe-canonical-refs-only")]),
    ]);
    let verify_ref = canonical_hash(&verify);
    debug_assert!(!verify_ref.is_empty());
    let rollup_input = crate::playback::ReplayRollupInput {
        expected_ref: Some(verify_ref.clone()),
        value: verify.clone(),
    };
    let rollup = crate::playback::rollup_replay_receipts(&[rollup_input]).expect("rollup");
    debug_assert!(!rollup.rollup_ref.is_empty());
    let index = crate::playback::index_replay_evidence(&[
        crate::playback::ReplayIndexInput {
            expected_ref: Some(verify_ref),
            value: verify.clone(),
        },
        crate::playback::ReplayIndexInput {
            expected_ref: Some(rollup.rollup_ref.clone()),
            value: rollup.value.clone(),
        },
    ])
    .expect("index");
    vec![verify, divergence, rollup.value, index.value]
}

fn provenance_and_retention(root: &Path) -> Vec<IoValue> {
    let artifact_ref = test_ref("provenance-artifact");
    let provenance = crate::lineage_meta::synthetic_reviewed_record(&artifact_ref).expect("record");
    let evaluation = crate::lineage_meta::evaluate(&crate::lineage_meta::EvaluationInput {
        operation: "install",
        profile: "node-control",
        artifact_ref: &artifact_ref,
        provenance_values: std::slice::from_ref(&provenance),
        build_verification_values: &[],
        prior_diagnostics: &[],
    })
    .expect("evaluate");
    let class = crate::custody::class_profile_value(&crate::custody::ClassProfileInput {
        class_name: crate::custody::CLASS_DURABLE_VALUE.to_string(),
        minimum_age_seconds: 0,
        maximum_age_seconds: None,
        deletion_authority_ref: test_ref("deletion-authority"),
        policy_refs: vec![test_ref("policy")],
        has_secret_redaction_hook: true,
        has_remote_gc_plan: false,
        can_compact: false,
    })
    .expect("class profile");
    let index = crate::custody::reference_index_value(&crate::custody::ReferenceIndexInput {
        object_ref: test_ref("pinned-object"),
        object_kind: "chunk".to_string(),
        pin_refs: vec![test_ref("pin-a")],
        retained_refs: Vec::new(),
        tombstone_refs: Vec::new(),
        remote_refs: Vec::new(),
        is_complete: true,
    })
    .expect("reference index");
    let gc = gc_case(root, GcCaseSpec {
        label: "gc",
        subsystem: "ledger-gc",
    });
    let chain = [&gc.plan.value, &gc.apply.value, &gc.execution.value, &gc.audit.value].map(io);
    debug_assert!(!artifact_ref.is_empty());
    debug_assert_eq!(chain.len(), 4);
    [provenance, evaluation.receipt_value, class, index].into_iter().chain(chain).collect()
}

#[test]
fn ledger_classification_listing_matches_capture() {
    let root = temp_dir("catalog-parity-labels");
    let registry = root.join("registry");
    std::fs::create_dir_all(&registry).expect("registry");
    let ledger = root.join("ledger");
    let mut values = vec![octet_baseline()];
    values.extend(octet_evidence());
    values.extend(receipts_and_verifications());
    values.extend(replay_chain());
    values.extend(provenance_and_retention(&root.join("retention")));
    for value in &values {
        crate::journal::import_artifact(&ledger, value).expect("import labelled artifact");
    }
    let listed = crate::inventory::list(&registry, Some(&ledger), &ListInput {
        kind: None,
        visibility: VisibilityInput::default(),
    })
    .expect("list ledger");
    let observed = (listed.items.len(), listed.result_ref, canonical_hash(&listed.receipt_value));
    let expected = (
        26,
        "blake3:36c44dbd19bd7ecab5edd822bd76cfd6cd75bd31056f705aee97157c9342a82d".to_string(),
        "blake3:a39b7125d7897a100fe5cc4c590dc9bfee5bd7a0f2c7d5435268befbde4edffc".to_string(),
    );
    assert_eq!(observed, expected);
}
