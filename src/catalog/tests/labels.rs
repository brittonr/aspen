//! End-to-end classification parity: a ledger of every kernel-labelled artifact kind the
//! capture built (Octet evidence, replay, provenance, upgrade, retention class/index and GC
//! chain) lists to the result the pre-extraction root produced at commit `493563368`.

use super::support::*;
use crate::catalog::*;

const GATE_COUNTS: [&str; 6] = ["findings", "warnings", "errors", "notes", "critical", "other"];

fn field(label: &'static str, value: &str) -> IoValue {
    record(label, vec![string(value)])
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
        string(crate::preserves_rail::OCTET_WARNING_BASELINE_SCHEMA),
        field("scope", "workspace"),
        field("created-at", "2026-05-31T00:00:00Z"),
        field("expires-at", "2026-06-30T00:00:00Z"),
        field("octet-config-hash", "b3:config"),
        field("octet-profile-hash", "b3:profile"),
        field("toolchain", "rustc-test"),
        field("source-snapshot", &test_ref("source-snapshot")),
        record("finding-keys", vec![sequence(vec![string("k1"), string("k2")])]),
        record("critical-finding-keys", vec![sequence(vec![string("k1")])]),
        record("allowed-profiles", vec![sequence(vec![string("quarantine-ci")])]),
        record("burn-down", vec![
            record("total", vec![count_value(2)]),
            record("target-next", vec![count_value(1)]),
            field("deadline", "2026-06-30T00:00:00Z"),
        ]),
        record("review-refs", vec![sequence(vec![string(test_ref("octet-review"))])]),
        checks_value(&["baseline-findings-keyed"]),
    ])
}

fn octet_evidence() -> Vec<IoValue> {
    let review_refs = sequence(vec![string(test_ref("review-a")), string(test_ref("review-b"))]);
    let manifest = |profile: IoValue, expires: &str| {
        let fields = vec![
            string("s"),
            profile,
            field("expires-at", expires),
            items("finding-keys", 4),
            string("a"),
            string("b"),
        ];
        record("octet-review-manifest-v1", fields)
    };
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
            field("decision", "pass"),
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
        ]),
        manifest(field("profile", "strict"), "2026-07-01"),
        manifest(string("strict"), "2026-07-02"),
        record("octet-gate-policy-v1", vec![
            string("s"),
            field("profile", "strict"),
            string("a"),
            items("required-artifacts", 2),
            string("b"),
            items("critical-lints", 5),
            string("c"),
            string("d"),
        ]),
        fields_with("octet-gate-receipt-v1", 15, vec![(1, field("decision", "deny")), (12, counts(&GATE_COUNTS))]),
        fields_with("octet-source-gate-requirement-v1", 10, vec![
            (1, field("consumer", "upgrade-plan")),
            (4, items("source-scope", 2)),
        ]),
        fields_with("octet-source-gate-validation-v1", 13, vec![
            (1, field("decision", "pass")),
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
    let mut fixture = vec![
        (0, string(crate::preserves_rail::DETERMINISTIC_REPLAY_VERIFY_SCHEMA)),
        (1, string("pass")),
        (10, field("divergence", "none")),
    ];
    fixture.extend(
        refs.into_iter()
            .zip(values)
            .enumerate()
            .map(|(index, (label, value))| (index + 2, field(label, value))),
    );
    vec![
        record("upgrade-receipt-v1", vec![
            string(crate::preserves_rail::UPGRADE_RECEIPT_SCHEMA),
            field("operation", "session-create"),
            field("decision", "pass"),
            field("session", "session-catalog"),
            field("plan", &test_ref("plan")),
            record("task", vec![record("none", Vec::new())]),
            record("refs", vec![sequence(Vec::new())]),
            checks_value(&["canonical-receipt"]),
        ]),
        record("provenance-receipt-v1", vec![
            string(crate::preserves_rail::PROVENANCE_RECEIPT_SCHEMA),
            field("decision", "deny"),
            field("operation", "install"),
            field("profile", "node-control"),
            string("x"),
            field("trust-state", "unknown"),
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
        string(crate::preserves_rail::DETERMINISTIC_REPLAY_VERIFY_SCHEMA),
        string("pass"),
        field("expected-report-ref", &test_ref("expected-report")),
        field("actual-report-ref", &test_ref("actual-report")),
        field("final-state-ref", &test_ref("final-state")),
        field("divergence", "none"),
        checks_value(&["report-replayed", "final-state-bound", "no-divergence"]),
    ]);
    let divergence = record("deterministic-first-divergence-v1", vec![
        string(crate::preserves_rail::DETERMINISTIC_FIRST_DIVERGENCE_SCHEMA),
        field("kind", "effect-response"),
        field("turn-id", "turn:1"),
        field("actor-id", "actor:helper"),
        field("log-position", "0"),
        field("handler-profile-ref", &test_ref("handler-profile")),
        field("expected-ref", &test_ref("expected-effect")),
        field("actual-ref", &test_ref("actual-effect")),
        sequence(vec![string("safe-canonical-refs-only")]),
    ]);
    let verify_ref = canonical_hash(&verify);
    let rollup_input = crate::deterministic_replay::ReplayRollupInput {
        expected_ref: Some(verify_ref.clone()),
        value: verify.clone(),
    };
    let rollup = crate::deterministic_replay::rollup_replay_receipts(&[rollup_input]).expect("rollup");
    let index = crate::deterministic_replay::index_replay_evidence(&[
        crate::deterministic_replay::ReplayIndexInput {
            expected_ref: Some(verify_ref),
            value: verify.clone(),
        },
        crate::deterministic_replay::ReplayIndexInput {
            expected_ref: Some(rollup.rollup_ref.clone()),
            value: rollup.value.clone(),
        },
    ])
    .expect("index");
    vec![verify, divergence, rollup.value, index.value]
}

fn provenance_and_retention(root: &Path) -> Vec<IoValue> {
    let artifact_ref = test_ref("provenance-artifact");
    let provenance = crate::provenance::synthetic_reviewed_record(&artifact_ref).expect("record");
    let evaluation = crate::provenance::evaluate(&crate::provenance::EvaluationInput {
        operation: "install",
        profile: "node-control",
        artifact_ref: &artifact_ref,
        provenance_values: std::slice::from_ref(&provenance),
        build_verification_values: &[],
        prior_diagnostics: &[],
    })
    .expect("evaluate");
    let class = crate::retention::class_profile_value(&crate::retention::ClassProfileInput {
        class_name: crate::retention::CLASS_DURABLE_VALUE.to_string(),
        minimum_age_seconds: 0,
        maximum_age_seconds: None,
        deletion_authority_ref: test_ref("deletion-authority"),
        policy_refs: vec![test_ref("policy")],
        has_secret_redaction_hook: true,
        has_remote_gc_plan: false,
        can_compact: false,
    })
    .expect("class profile");
    let index = crate::retention::reference_index_value(&crate::retention::ReferenceIndexInput {
        object_ref: test_ref("pinned-object"),
        object_kind: "chunk".to_string(),
        pin_refs: vec![test_ref("pin-a")],
        retained_refs: Vec::new(),
        tombstone_refs: Vec::new(),
        remote_refs: Vec::new(),
        is_complete: true,
    })
    .expect("reference index");
    let gc = gc_case(root, "gc", "ledger-gc");
    let chain = [&gc.plan.value, &gc.apply.value, &gc.execution.value, &gc.audit.value].map(io);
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
        crate::ledger::import_artifact(&ledger, value).expect("import labelled artifact");
    }
    let listed = crate::catalog::list(&registry, Some(&ledger), &ListInput {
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
