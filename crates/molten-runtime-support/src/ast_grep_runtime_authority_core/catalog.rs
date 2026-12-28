use super::*;

pub fn requires_fresh_scan(receipt: &AuditReceipt, current_rule_bundle_hash: &str) -> bool {
    // r[impl aspen.ast_grep_runtime_authority_audits.identity]
    receipt.rule_bundle_hash != current_rule_bundle_hash
}

/// The runtime spine: the shell runtime, the node runtime facade with its kernel builders, and the
/// dataspace kernel.
const CORE_RUNTIME_SCAN_SCOPES: &[&str] = &[
    "crates/molten-engine-shell/src/**/*.rs",
    "src/node/runtime.rs",
    "crates/molten-dataspace-core/src/**/*.rs",
    "crates/molten-service-fsm-core/src/bindings/**/*.rs",
];

/// The node control plane: the shell's node modules and CLI, and the service FSM kernel they
/// delegate to.
const NODE_CONTROL_SCAN_SCOPES: &[&str] = &[
    "src/node/**/*.rs",
    "crates/molten-cli/src/cli/ops/node/**/*.rs",
    "crates/molten-service-fsm-core/src/**/*.rs",
];

/// The plugin host shell and the kernel that owns its manifest admission and lifecycle decisions.
const PLUGIN_HOST_GLOBS: &[&str] = &[
    "src/extension/**/*.rs",
    "crates/molten-catalog-upgrades-core/src/**/*.rs",
    "docs/plugin-extension-contracts/**/*.ncl",
];

pub(super) fn required_surfaces() -> Vec<AuditSurface> {
    vec![
        surface("core-runtime", CORE_RUNTIME_SCAN_SCOPES),
        surface("node-control", NODE_CONTROL_SCAN_SCOPES),
        surface("effect-handlers", &[
            "crates/molten-actions/src/**/*.rs",
            "crates/molten-runtime-support/src/supplies/**/*.rs",
            "crates/molten-capability-authority-core/src/**/*.rs",
            "crates/molten-resources-core/src/**/*.rs",
        ]),
        surface("plugin-host", PLUGIN_HOST_GLOBS),
        surface("sealed-repro", &["src/harness/**/*.rs", "crates/molten-cli/src/cli/runtime/repro/**/*.rs"]),
        surface("iroh-transport", &[
            "src/iroh/**/*.rs",
            "crates/molten-transport-fabric/src/transport/**/*.rs",
        ]),
        surface("policy-evidence-gates", &[
            "src/evidence/**/*.rs",
            "crates/molten-evidence-proof-core/src/**/*.rs",
            "cairn-policy/**/*.ncl",
        ]),
        surface("operator-workflow", &["src/operator/**/*.rs", "docs/production-*.ncl"]),
        surface("local-store-adapters", &[
            "crates/molten-artifacts/src/bounds.rs",
            "src/chunk/store.rs",
            "src/chunk/store/**/*.rs",
            "src/retention/**/*.rs",
            "crates/molten-retention-core/src/**/*.rs",
            "src/remote/dataspace/**/*.rs",
            "src/iroh/exchange/**/*.rs",
        ]),
        surface("test-workspace-shells", &[
            "src/test/support.rs",
            "src/test/workspace.rs",
            "src/test/bridge.rs",
            "src/test/tests.rs",
            "crates/molten-cli/src/main/tests/ops/helpers.rs",
            "crates/molten-local-materialization/src/local_store/tests.rs",
            "src/chunk/store/tests/mod.rs",
            "src/retention/tests/verdicts.rs",
            "src/retention/tests/screening/forgery.rs",
            "src/remote/dataspace/tests/workspace.rs",
            "src/iroh/exchange/tests/support.rs",
            "src/evidence/chain/tests/support.rs",
            "src/node/daemon/tests/lifecycle/startup.rs",
            "src/node/daemon/tests/lifecycle/mailbox.rs",
            "src/node/daemon/tests/lifecycle/looping.rs",
            "src/node/daemon/tests/services/loopbacks.rs",
            "src/node/daemon/tests/services/supervisors.rs",
            "tests/cliharness/config/happy.rs",
            "tests/cliharness/support/command.rs",
            "tests/cliharness/support/archive.rs",
            "tests/cliharness/support/nodeops.rs",
        ]),
        surface("node-state-adapters", &[
            "src/node/daemon.rs",
            "src/node/daemon/**/*.rs",
            "src/node/ingress/*.rs",
            "src/node/identity/outcomes.rs",
            "src/node/identity/storage.rs",
            "src/job/dag/admission/gatekeeping.rs",
            "src/job/dag/execution/{launches,targeting}.rs",
            "src/job/dag/runner/{caching,emit,ingest,operators}.rs",
            "crates/molten-job-dag-core/src/**/*.rs",
        ]),
        surface("filesystem-materializers", &[
            "crates/molten-cli/src/cli/runtime/repro/bundle.rs",
            "crates/molten-cli/src/cli/runtime/repro/bundle/unpack.rs",
            "src/retention/parcel/**/*.rs",
            "src/retention/rehearsal.rs",
            "crates/molten-cli/src/cli/ops/dogfood/{archive,io}.rs",
            "src/operator/dogfood/storage.rs",
            "src/operator/dogfood/staging.rs",
        ]),
    ]
}

pub(super) fn inventory_rules() -> Vec<AuditRule> {
    vec![
        inventory_rule("ambient-filesystem-call", "ambient-filesystem", "std::fs::*"),
        inventory_rule("ambient-process-command", "ambient-process", "std::process::Command::new"),
        inventory_rule("ambient-network-bind", "ambient-network", "std::net::TcpListener::bind"),
        inventory_rule("ambient-clock-now", "ambient-clock", "std::time::SystemTime::now"),
        inventory_rule("ambient-random-thread-rng", "ambient-random", "rand::thread_rng"),
        inventory_rule("credential-env-var", "credential-access", "std::env::var"),
        inventory_rule("plugin-dynamic-load", "plugin-loading", "libloading::Library::new"),
        inventory_rule("unsafe-block", "unsafe-hotspot", "unsafe block"),
        inventory_rule("panic-bypass", "panic-hotspot", "panic!"),
        inventory_rule("direct-authority-bypass", "direct-authority-bypass", "AuthorityBypass::admit"),
        blocking_rule(
            "store-ambient-filesystem-call",
            "ambient-filesystem",
            "std::fs/fs child calls and ambient root reacquisition in converted stores",
            STORE_POSITIVE_FIXTURE_PATH,
            STORE_NEGATIVE_FIXTURE_PATH,
        ),
        blocking_rule(
            "test-ambient-temp-workspace",
            "ambient-filesystem",
            "predictable ambient temp roots and broad prefix cleanup in converted test helpers",
            TEST_WORKSPACE_POSITIVE_FIXTURE_PATH,
            TEST_WORKSPACE_NEGATIVE_FIXTURE_PATH,
        ),
        blocking_rule(
            "materialization-ambient-output",
            "ambient-filesystem",
            "ambient descendant I/O and generic archive unpack in converted materializers",
            MATERIALIZATION_POSITIVE_FIXTURE_PATH,
            MATERIALIZATION_NEGATIVE_FIXTURE_PATH,
        ),
        blocking_rule(
            "node-state-ambient-filesystem-call",
            "ambient-filesystem",
            "ambient descendant I/O in converted node-state daemon, identity, and target-job paths",
            NODE_STATE_POSITIVE_FIXTURE_PATH,
            NODE_STATE_NEGATIVE_FIXTURE_PATH,
        ),
        blocking_rule(
            "node-state-root-reacquisition",
            "direct-authority-bypass",
            "ambient DirectoryRoot/Scope reopening in inner node and target-job paths",
            NODE_STATE_POSITIVE_FIXTURE_PATH,
            NODE_STATE_CARRIED_NEGATIVE_FIXTURE_PATH,
        ),
    ]
}

fn surface(id: &str, scan_scopes: &[&str]) -> AuditSurface {
    AuditSurface {
        id: id.to_string(),
        scan_scopes: scan_scopes.iter().map(|scope| (*scope).to_string()).collect(),
    }
}

fn inventory_rule(id: &str, category: &str, pattern_summary: &str) -> AuditRule {
    AuditRule {
        id: id.to_string(),
        category: category.to_string(),
        pattern_summary: pattern_summary.to_string(),
        posture: RulePosture::Inventory,
        rule_path: rule_path(id),
        positive_fixture: Some(POSITIVE_FIXTURE_PATH.to_string()),
        negative_fixture: Some(NEGATIVE_FIXTURE_PATH.to_string()),
    }
}

fn blocking_rule(
    id: &str,
    category: &str,
    pattern_summary: &str,
    positive_fixture: &str,
    negative_fixture: &str,
) -> AuditRule {
    // r[impl molten.chunk_store.cap_std_regression_gate]
    // r[impl molten.testing.cap_std_regression_gate]
    // r[impl molten.filesystem_materialization.regression_gate]
    // r[impl molten.node.cap_std_regression_gate]
    AuditRule {
        id: id.to_string(),
        category: category.to_string(),
        pattern_summary: pattern_summary.to_string(),
        posture: RulePosture::Blocking,
        rule_path: rule_path(id),
        positive_fixture: Some(positive_fixture.to_string()),
        negative_fixture: Some(negative_fixture.to_string()),
    }
}

pub(super) fn rule_path(id: &str) -> String {
    format!("{RULE_DIRECTORY}/{id}.{RULE_FILE_EXTENSION}")
}

pub(super) fn required_non_claims() -> Vec<String> {
    REQUIRED_NON_CLAIMS.iter().map(|non_claim| (*non_claim).to_string()).collect()
}

pub(super) fn require_items<'a>(
    label: &str,
    required: &[&str],
    actual: impl Iterator<Item = &'a str>,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) {
    let actual = actual.collect::<std::collections::BTreeSet<_>>();
    for required_item in required {
        if !actual.contains(required_item) {
            diagnostics.push_item(format!("missing ast-grep audit {label}: {required_item}"));
        }
    }
}

pub(super) fn finding_rule_ids(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .map(|finding| finding.rule_id.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn diagnostics_or(success: &str, diagnostics: &[String]) -> String {
    if diagnostics.is_empty() {
        success.to_string()
    } else {
        diagnostics.join("; ")
    }
}

pub(super) fn check(name: &str, diagnostics: Vec<String>, success: &str) -> ReceiptCheck {
    ReceiptCheck {
        name: name.to_string(),
        passed: diagnostics.is_empty(),
        diagnostic: diagnostics_or(success, &diagnostics),
    }
}

pub(super) fn is_content_ref(value: &str) -> bool {
    value.strip_prefix(CONTENT_REF_PREFIX).is_some_and(|digest| {
        digest.len() == BLAKE3_HEX_DIGEST_LEN && digest.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}
