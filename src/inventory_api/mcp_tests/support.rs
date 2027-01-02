//! Registry, replay, and retention GC fixtures the agent console shell tests share.

pub(super) type IoValue = preserves::IOValue;
pub(super) type Path = std::path::Path;

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::codec::record(label, fields)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::codec::string(value)
}

pub(super) struct ArgLabel(pub &'static str);

pub(super) fn arg(label: ArgLabel, value: &str) -> IoValue {
    record(label.0, vec![string(value)])
}

pub(super) fn checks_value(names: &[&str]) -> IoValue {
    let checks = names.iter().map(|name| record("check", vec![string(name), string("pass")])).collect();
    record("checks", vec![crate::codec::sequence(checks)])
}

pub(super) fn parse_text(source: &str) -> IoValue {
    crate::codec::parse_text(source).expect("parse fixture text")
}

pub(super) fn to_text(value: &IoValue) -> String {
    crate::codec::to_text(value).expect("render MCP value")
}

pub(super) fn canonical_hash(value: &IoValue) -> String {
    crate::codec::canonical_hash(value).expect("canonical hash")
}

pub(super) fn test_ref(label: &str) -> String {
    canonical_hash(&record("catalog-mcp-test-ref", vec![string(label)]))
}

pub(super) fn request(tool: &str, args: Vec<IoValue>) -> IoValue {
    crate::inventory_api::mcp_request_value(tool, args).expect("MCP request")
}

pub(super) fn call(registry: &Path, ledger_root: Option<&Path>, request: &IoValue) -> crate::inventory_api::Call {
    crate::inventory_api::call(registry, ledger_root, request).expect("MCP call")
}

pub(super) fn temp_dir(name: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_temp_dirs();
    static TEMP_DIR_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nonce = TEMP_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}-{nonce}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

pub(super) fn install_fixture(
    root: &Path,
    kind: &str,
    payload: IoValue,
    dependency_refs: &[String],
    schema_refs: &[String],
) -> crate::objects::ArtifactInstall {
    crate::objects::install_artifact(root, &crate::objects::ArtifactInstallInput {
        kind: kind.to_string(),
        payload,
        schema_refs: schema_refs.to_vec(),
        dependency_refs: dependency_refs.to_vec(),
        effect_manifest_ref: None,
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
        installer_ref: test_ref("installer"),
        capability_refs: vec![test_ref("capability")],
    })
    .expect("install fixture")
}

/// Refs a replay evidence case binds.
pub(super) struct ReplayCase {
    pub expected_report_ref: String,
    pub final_state_ref: String,
    pub actual_ref: String,
    pub handler_profile_ref: String,
}

fn replay_records(fixture: &ReplayCase) -> (IoValue, IoValue) {
    let verify = record("deterministic-replay-verify-v1", vec![
        string(crate::codec::DETERMINISTIC_REPLAY_VERIFY_SCHEMA),
        string("deny"),
        arg(ArgLabel("expected-report-ref"), &fixture.expected_report_ref),
        arg(ArgLabel("actual-report-ref"), &test_ref("replay-actual-report")),
        arg(ArgLabel("final-state-ref"), &fixture.final_state_ref),
        arg(ArgLabel("divergence"), "effect-response"),
        checks_value(&["evidence-only", "no-authority-grant"]),
    ]);
    let divergence = record("deterministic-first-divergence-v1", vec![
        string(crate::codec::DETERMINISTIC_FIRST_DIVERGENCE_SCHEMA),
        arg(ArgLabel("kind"), "effect-response"),
        arg(ArgLabel("turn-id"), "turn:0001"),
        arg(ArgLabel("actor-id"), "actor:helper"),
        arg(ArgLabel("log-position"), "0"),
        arg(ArgLabel("handler-profile-ref"), &fixture.handler_profile_ref),
        arg(ArgLabel("expected-ref"), &test_ref("replay-expected-effect")),
        arg(ArgLabel("actual-ref"), &fixture.actual_ref),
        checks_value(&["evidence-only", "first-divergence"]),
    ]);
    debug_assert!(verify.is_record());
    debug_assert!(divergence.is_record());
    (verify, divergence)
}

/// Imports a denied replay verification, its first divergence, rollup, and index.
pub(super) fn replay_case(ledger_root: &Path) -> ReplayCase {
    let fixture = ReplayCase {
        expected_report_ref: test_ref("replay-expected-report"),
        final_state_ref: test_ref("replay-final-state"),
        actual_ref: test_ref("replay-actual-effect"),
        handler_profile_ref: test_ref("replay-handler-profile"),
    };
    let (verify, divergence) = replay_records(&fixture);
    let verify_ref = canonical_hash(&verify);
    debug_assert!(!verify_ref.is_empty());
    let rollup = crate::playback::rollup_replay_receipts(&[crate::playback::ReplayRollupInput {
        expected_ref: Some(verify_ref.clone()),
        value: verify.clone(),
    }])
    .expect("replay rollup");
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
    for value in [&verify, &divergence, &rollup.value, &index.value] {
        crate::journal::import_artifact(ledger_root, value).expect("import replay evidence");
    }
    debug_assert!(ledger_root.is_dir());
    fixture
}
