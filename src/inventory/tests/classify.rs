//! Catalog classification of ledger replay, provenance, and retention GC evidence, searched
//! through the shell.

use super::support::*;
use crate::inventory::*;

type IoValue = preserves::IOValue;
type Path = std::path::Path;

struct Values {
    verify: IoValue,
    divergence: IoValue,
    rollup: IoValue,
    index: IoValue,
}

struct ReplayRefs<'a> {
    expected_report_ref: &'a str,
    actual_report_ref: &'a str,
    final_state_ref: &'a str,
}

fn verify_value(refs: &ReplayRefs<'_>) -> IoValue {
    record("deterministic-replay-verify-v1", vec![
        string(crate::codec::DETERMINISTIC_REPLAY_VERIFY_SCHEMA),
        string("pass"),
        record("expected-report-ref", vec![string(refs.expected_report_ref)]),
        record("actual-report-ref", vec![string(refs.actual_report_ref)]),
        record("final-state-ref", vec![string(refs.final_state_ref)]),
        record("divergence", vec![string("none")]),
        checks_value(&["report-replayed", "final-state-bound", "no-divergence"]),
    ])
}

fn divergence_value() -> IoValue {
    record("deterministic-first-divergence-v1", vec![
        string(crate::codec::DETERMINISTIC_FIRST_DIVERGENCE_SCHEMA),
        record("kind", vec![string("effect-response")]),
        record("turn-id", vec![string("turn:1")]),
        record("actor-id", vec![string("actor:helper")]),
        record("log-position", vec![string("0")]),
        record("handler-profile-ref", vec![string(test_ref("handler-profile"))]),
        record("expected-ref", vec![string(test_ref("expected-effect"))]),
        record("actual-ref", vec![string(test_ref("actual-effect"))]),
        sequence(vec![string("safe-canonical-refs-only")]),
    ])
}

fn seed_values(refs: &ReplayRefs<'_>) -> Values {
    let verify = verify_value(refs);
    let verify_ref = canonical_hash(&verify);
    debug_assert!(!verify_ref.is_empty());
    let rollup = crate::playback::rollup_replay_receipts(&[crate::playback::ReplayRollupInput {
        expected_ref: Some(verify_ref.clone()),
        value: verify.clone(),
    }])
    .expect("replay rollup");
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
    .expect("replay index");
    Values {
        verify,
        divergence: divergence_value(),
        rollup: rollup.value,
        index: index.value,
    }
}

fn import_values(ledger_root: &Path, values: &Values) {
    let verify_import = crate::journal::import_artifact(ledger_root, &values.verify).expect("import replay verify");
    crate::journal::import_artifact(ledger_root, &values.divergence).expect("import first divergence");
    let rollup_import = crate::journal::import_artifact(ledger_root, &values.rollup).expect("import replay rollup");
    let index_import = crate::journal::import_artifact(ledger_root, &values.index).expect("import replay index");
    let kinds = (verify_import.artifact_kind, rollup_import.artifact_kind, index_import.artifact_kind);
    let expected = ("deterministic-replay-verify-receipt", "deterministic-replay-rollup", "deterministic-replay-index");
    assert_eq!((kinds.0.as_str(), kinds.1.as_str(), kinds.2.as_str()), expected);
}

fn search(registry: &Path, ledger_root: &Path, filters: Vec<Filter>) -> crate::inventory::QueryResult {
    crate::inventory::search(registry, Some(ledger_root), &SearchInput {
        root_refs: Vec::new(),
        include_dependencies: true,
        include_dependents: true,
        filters,
        visibility: VisibilityInput::default(),
    })
    .expect("catalog search")
}

fn assert_found_text(registry: &Path, ledger_root: &Path, filters: Vec<Filter>, needles: &[&str]) {
    let found = search(registry, ledger_root, filters);
    assert_eq!(found.items.len(), 1);
    let text = to_text(&found.value);
    for needle in needles {
        assert!(text.contains(needle), "missing catalog text {needle}");
    }
}

#[test]
fn classifies_generic_replay_receipts_and_divergence() {
    let dir = temp_dir("catalog-replay");
    let (registry, ledger_root) = (dir.join("registry"), dir.join("ledger"));
    let (expected_report_ref, actual_report_ref) = (test_ref("expected-report"), test_ref("actual-report"));
    let final_state_ref = test_ref("final-state");
    import_values(
        &ledger_root,
        &seed_values(&ReplayRefs {
            expected_report_ref: &expected_report_ref,
            actual_report_ref: &actual_report_ref,
            final_state_ref: &final_state_ref,
        }),
    );
    let verify_filters = vec![
        Filter::LedgerKind("deterministic-replay-verify-receipt".to_string()),
        Filter::ReceiptDecision("pass".to_string()),
        Filter::Text(format!("replay-final-state:{final_state_ref}")),
    ];
    let verify_needles = [
        "deterministic-replay:verify",
        &expected_report_ref,
        &actual_report_ref,
        &final_state_ref,
    ];
    assert_found_text(&registry, &ledger_root, verify_filters, &verify_needles);
    let divergence = vec![Filter::Text("replay-divergence:effect-response".to_string())];
    assert_found_text(&registry, &ledger_root, divergence, &["deterministic-replay:first-divergence"]);
    let rollup = vec![
        Filter::LedgerKind("deterministic-replay-rollup".to_string()),
        Filter::Text("replay-rollup-decision:pass".to_string()),
        Filter::Text("replay-rollup-total:1".to_string()),
    ];
    assert_found_text(&registry, &ledger_root, rollup, &["deterministic-replay:rollup"]);
    let index = vec![
        Filter::LedgerKind("deterministic-replay-index".to_string()),
        Filter::Text("replay-index-decision:pass".to_string()),
        Filter::Text("replay-index-rollups:1".to_string()),
        Filter::Text(format!("replay-index-final-state:{final_state_ref}")),
    ];
    assert_found_text(&registry, &ledger_root, index, &["deterministic-replay:index"]);
}

#[test]
fn classifies_provenance_records_receipts_and_build_evidence() {
    let dir = temp_dir("catalog-provenance");
    let (registry, ledger_root) = (dir.join("registry"), dir.join("ledger"));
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
    .expect("evaluate provenance");
    crate::journal::import_artifact(&ledger_root, &provenance).expect("import record");
    crate::journal::import_artifact(&ledger_root, &evaluation.receipt_value).expect("import receipt");
    let found = search(&registry, &ledger_root, vec![Filter::Text("provenance-trust-state:reviewed".to_string())]);
    assert!(!found.items.is_empty());
    let text = to_text(&found.value);
    assert!(text.contains("provenance:record"));
    assert!(text.contains("provenance:receipt"));
}

#[test]
fn gc_chain_artifacts_are_catalog_searchable() {
    let dir = temp_dir("catalog-retention-gc");
    let (registry, ledger_root) = (dir.join("registry"), dir.join("ledger"));
    let fixture = gc_case(&dir.join("retention"), GcCaseSpec {
        label: "catalog-retention-gc",
        subsystem: "ledger-gc",
    });
    for value in [
        &fixture.plan.value,
        &fixture.apply.value,
        &fixture.execution.value,
        &fixture.audit.value,
    ] {
        crate::journal::import_artifact(&ledger_root, &io(value)).expect("import GC chain artifact");
    }
    let found = search(&registry, &ledger_root, vec![
        Filter::Text(format!("retention-gc-object:{}", fixture.object_ref)),
        Filter::Text("retention-gc-subsystem:ledger-gc".to_string()),
    ]);
    assert_eq!(found.items.len(), 4);
    let text = to_text(&found.value);
    let stages = [
        "retention-gc:plan",
        "retention-gc:apply",
        "retention-gc:execute",
        "retention-gc:audit",
    ];
    let refs = [
        &fixture.plan.plan_ref,
        &fixture.apply.apply_ref,
        &fixture.execution.execution_ref,
    ];
    for needle in stages.into_iter().chain(refs.iter().map(|reference| reference.as_str())) {
        assert!(text.contains(needle), "missing {needle}");
    }
    let audit = search(&registry, &ledger_root, vec![Filter::LedgerKind("retention-gc-audit".to_string())]);
    assert_eq!(audit.items.len(), 1);
    assert!(to_text(&audit.value).contains("retention-gc:audit"));
}
