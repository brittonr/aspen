use super::*;

pub(super) const AST_GREP_VERSION_FIXTURE: &str = "ast-grep 0.39.5";
pub(super) const RUN_REF_FIXTURE: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
/// The scanned inventory measured for fixture receipts; every fixture finding path is part of it.
pub(super) const SCANNED_SOURCES: &[ContentSource<'static>] = &[
    ContentSource {
        path: "src/cli/evidence/gate/io.rs",
        bytes: b"fn gate_io() {}\n",
    },
    ContentSource {
        path: "src/chunk/store/local/ingest.rs",
        bytes: b"fn store() {}\n",
    },
    ContentSource {
        path: "crates/molten-cli/src/cli/runtime/repro/bundle.rs",
        bytes: b"fn bundle() {}\n",
    },
    ContentSource {
        path: "src/node/daemon/live/inbound.rs",
        bytes: b"fn daemon() {}\n",
    },
    ContentSource {
        path: "src/extension/mod.rs",
        bytes: b"fn host() {}\n",
    },
];
pub(super) const STALE_RULE_BUNDLE_REF: &str =
    "blake3:3333333333333333333333333333333333333333333333333333333333333333";

macro_rules! rule_file {
    ($id:literal) => {
        (
            concat!("tools/ast-grep/runtime-authority/rules/", $id, ".yml"),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../tools/ast-grep/runtime-authority/rules/",
                $id,
                ".yml"
            ))
            .as_slice(),
        )
    };
}

/// The checked-in YAML bytes of every rule the default Rust profile declares.
pub(super) const DEFAULT_PROFILE_RULE_FILES: &[(&str, &[u8])] = &[
    rule_file!("ambient-filesystem-call"),
    rule_file!("ambient-process-command"),
    rule_file!("ambient-network-bind"),
    rule_file!("ambient-clock-now"),
    rule_file!("ambient-random-thread-rng"),
    rule_file!("credential-env-var"),
    rule_file!("plugin-dynamic-load"),
    rule_file!("unsafe-block"),
    rule_file!("panic-bypass"),
    rule_file!("direct-authority-bypass"),
    rule_file!("store-ambient-filesystem-call"),
    rule_file!("test-ambient-temp-workspace"),
    rule_file!("materialization-ambient-output"),
    rule_file!("node-state-ambient-filesystem-call"),
    rule_file!("node-state-root-reacquisition"),
];

pub(super) fn rule_sources(files: &[(&'static str, &'static [u8])]) -> Vec<ContentSource<'static>> {
    files.iter().map(|(path, bytes)| ContentSource { path, bytes }).collect()
}

pub(super) fn default_rule_bundle_hash(profile: &AuditProfile) -> String {
    rule_bundle_hash(profile, &rule_sources(DEFAULT_PROFILE_RULE_FILES)).expect("default rule bundle hash")
}

pub(super) fn scan_input(profile: AuditProfile, rule_bundle_hash: String, findings: Vec<Finding>) -> ScanInput {
    ScanInput {
        profile,
        ast_grep_version: AST_GREP_VERSION_FIXTURE.to_string(),
        rule_bundle_hash,
        scan_scope_hash: scan_scope_hash(SCANNED_SOURCES).expect("fixture scan scope"),
        evidence_gate_run_ref: RUN_REF_FIXTURE.to_string(),
        findings,
    }
}

/// Builds a fixture receipt against the checked-in rule YAML bytes and the fixture scanned
/// inventory. Deliberately shadows the glob-imported builder so every receipt test runs the
/// measured path.
pub(super) fn build_audit_receipt(input: ScanInput) -> AuditReceipt {
    let rule_sources = rule_sources(DEFAULT_PROFILE_RULE_FILES);
    super::build_audit_receipt(input, &ScanMeasurement {
        rule_sources: &rule_sources,
        scanned_sources: SCANNED_SOURCES,
    })
}

pub(super) struct FindingSpec<'a> {
    pub(super) rule_id: &'a str,
    pub(super) surface: &'a str,
    pub(super) path: &'a str,
}

pub(super) fn finding(spec: FindingSpec<'_>) -> Finding {
    Finding {
        rule_id: spec.rule_id.to_string(),
        surface: spec.surface.to_string(),
        path: spec.path.to_string(),
        message: format!("{} structural candidate", spec.rule_id),
    }
}

pub(super) fn failed_check<'a>(receipt: &'a AuditReceipt, name: &str) -> &'a ReceiptCheck {
    let check = receipt.checks.iter().find(|check| check.name == name).expect("named check");
    assert!(!check.passed, "{name} unexpectedly passed");
    check
}

mod receipts;
mod spec;
