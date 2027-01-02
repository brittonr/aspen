//! Replay and retention evidence tools, hidden refs and redaction defaults, short-id denials, and
//! the determinism property.

use super::support::*;

fn replay_search(
    registry: &Path,
    ledger_root: &Path,
    args: Vec<super::support::IoValue>,
) -> crate::inventory_api::Call {
    let replay = call(registry, Some(ledger_root), &request("search_replay_evidence", args));
    assert_eq!(replay.decision, "pass");
    replay
}

fn assert_replay_searches(registry: &Path, ledger_root: &Path, fixture: &ReplayCase) {
    let verify = replay_search(registry, ledger_root, vec![
        arg(ArgLabel("stage"), "verify"),
        arg(ArgLabel("decision"), "deny"),
        arg(ArgLabel("final-state-ref"), &fixture.final_state_ref),
    ]);
    let verify_text = to_text(&verify.response_value);
    assert!(verify_text.contains("deterministic-replay:verify"));
    assert!(verify_text.contains(&fixture.expected_report_ref));
    let divergence = replay_search(registry, ledger_root, vec![
        arg(ArgLabel("stage"), "first-divergence"),
        arg(ArgLabel("divergence"), "effect-response"),
        arg(ArgLabel("handler-profile-ref"), &fixture.handler_profile_ref),
        arg(ArgLabel("actual-ref"), &fixture.actual_ref),
    ]);
    let divergence_text = to_text(&divergence.response_value);
    assert!(divergence_text.contains("deterministic-replay:first-divergence"));
    assert!(divergence_text.contains("actor:helper"));
    assert!(to_text(&divergence.receipt_value).contains("mutating-tools-denied"));
    let rollup = replay_search(registry, ledger_root, vec![
        arg(ArgLabel("stage"), "rollup"),
        arg(ArgLabel("text"), "replay-rollup-decision:deny"),
    ]);
    assert!(to_text(&rollup.response_value).contains("deterministic-replay:rollup"));
    let index = replay_search(registry, ledger_root, vec![
        arg(ArgLabel("stage"), "index"),
        arg(ArgLabel("text"), "replay-index-decision:deny"),
    ]);
    assert!(to_text(&index.response_value).contains("deterministic-replay:index"));
}

#[test]
fn replay_evidence_named_tool_searches_decision_divergence_and_refs() {
    let root = temp_dir("catalog-mcp-replay-evidence");
    let (registry, ledger_root) = (root.join("registry"), root.join("ledger"));
    let fixture = replay_case(&ledger_root);
    assert_replay_searches(&registry, &ledger_root, &fixture);
}

#[test]
fn gc_named_tool_searches_audit_scope() {
    let root = temp_dir("catalog-mcp-retention-gc");
    let (registry, ledger_root) = (root.join("registry"), root.join("ledger"));
    let fixture = crate::inventory::tests::support::gc_case(
        &root.join("retention"),
        crate::inventory::tests::support::GcCaseSpec {
            label: "catalog-mcp-retention-gc",
            subsystem: "chunk-gc",
        },
    );
    let audit = crate::inventory::tests::support::io(&fixture.audit.value);
    crate::journal::import_artifact(&ledger_root, &audit).expect("import retention GC audit");
    let searched = call(
        &registry,
        Some(&ledger_root),
        &request("search_retention_gc", vec![
            arg(ArgLabel("stage"), "audit"),
            arg(ArgLabel("object-ref"), &fixture.object_ref),
            arg(ArgLabel("subsystem"), "chunk-gc"),
            arg(ArgLabel("execution-ref"), &fixture.execution.execution_ref),
        ]),
    );
    assert_eq!(searched.decision, "pass");
    let text = to_text(&searched.response_value);
    assert!(text.contains("retention-gc:audit"));
    assert!(text.contains(&fixture.execution.execution_ref));
}

#[test]
fn hidden_refs_stay_hidden_and_redacted_view_is_default() {
    let registry = temp_dir("catalog-mcp-hidden");
    let secret = install_fixture(&registry, "doc", parse_text("<doc <secret \"hidden-value\">>"), &[], &[]);
    let hidden_args = vec![
        arg(ArgLabel("text"), "hidden-value"),
        arg(ArgLabel("hidden-ref"), &secret.artifact_ref),
    ];
    let hidden = call(&registry, None, &request("catalog.search", hidden_args));
    assert_eq!(hidden.decision, "pass");
    assert!(!to_text(&hidden.response_value).contains(&secret.artifact_ref));
    let payload = record("payload", vec![crate::codec::true_value()]);
    let viewed = call(
        &registry,
        None,
        &request("catalog.view", vec![arg(ArgLabel("reference"), &secret.artifact_ref), payload]),
    );
    let text = to_text(&viewed.response_value);
    assert!(text.contains("redaction-marker-v1"));
    assert!(!text.contains("hidden-value"));
}

/// The one-character digest prefix two installed refs share.
fn shared_prefix(registry: &Path) -> String {
    let mut first_hex_seen = Vec::<char>::with_capacity(32);
    for index in 0..32 {
        let installed = install_fixture(registry, "doc", parse_text(&format!("<doc {index}>")), &[], &[]);
        let first_hex = char::from(installed.artifact_ref.as_bytes()[7]);
        if first_hex_seen.contains(&first_hex) {
            return installed.artifact_ref[7..8].to_string();
        }
        first_hex_seen.push(first_hex);
    }
    panic!("fixture collision within hex alphabet");
}

#[test]
fn short_id_ambiguity_denies_and_mutating_tools_fail_closed() {
    let registry = temp_dir("catalog-mcp-deny");
    let min_length = record("min-length", vec![crate::codec::u64_value(0)]);
    let short = call(
        &registry,
        None,
        &request("catalog.short_id", vec![record("prefix", vec![string(shared_prefix(&registry))]), min_length]),
    );
    assert_eq!(short.decision, "deny");
    assert!(to_text(&short.response_value).contains("ambiguous"));
    let malformed = call(&registry, None, &request("catalog.short_id", vec![arg(ArgLabel("prefix"), "blake3:")]));
    assert_eq!(malformed.decision, "deny");
    assert!(to_text(&malformed.response_value).contains("malformed full content ref"));
    let denied = call(&registry, None, &request("catalog.install", vec![arg(ArgLabel("kind"), "doc")]));
    assert_eq!(denied.decision, "deny");
    assert!(to_text(&denied.receipt_value).contains("mutating-tools-denied"));
}

// Durable catalog installs cost about 1.25 s per case under parallel tests and up to 4.4 s when the
// CI builder is saturated (10 cases took 12.5 s; 8 cases took 35 s). Hegel's TooSlow window (10
// valid cases in 30 s) is therefore load-dependent. The run is bounded explicitly instead: 8
// derandomized cases with TooSlow suppressed.
#[hegel::test(
    test_cases = 8,
    derandomize = true,
    database = None,
    suppress_health_check = [hegel::HealthCheck::TooSlow]
)]
fn hegel_mcp_calls_are_deterministic_and_readonly(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_000_000));
    let registry = temp_dir("catalog-mcp-hegel");
    install_fixture(&registry, "doc", record("doc", vec![string(format!("payload-{salt}"))]), &[], &[]);
    let list = request("catalog.list", vec![arg(ArgLabel("kind"), "doc")]);
    assert_eq!(call(&registry, None, &list).response_ref, call(&registry, None, &list).response_ref);
    assert_eq!(call(&registry, None, &request("catalog.delete", Vec::new())).decision, "deny");
}
