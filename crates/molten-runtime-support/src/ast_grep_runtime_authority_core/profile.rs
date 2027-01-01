use super::*;

#[path = "profile/model.rs"]
mod model;
#[path = "profile/ops.rs"]
mod ops;

pub use self::model::*;
pub use self::ops::*;

pub(super) const AST_GREP_PROFILE_ID: &str = "runtime-authority";
pub(super) const AST_GREP_TOOL_PREFIX: &str = "ast-grep ";
pub(super) const CONTENT_REF_PREFIX: &str = "blake3:";
pub(super) const BLAKE3_HEX_DIGEST_LEN: usize = 64;
pub(super) const FINDING_SHAPE_DIAGNOSTICS_MAX: usize = 3;
pub(super) const RECEIPT_DECISION_EVIDENCE_ONLY: &str = "evidence-only";
pub(super) const RECEIPT_DECISION_INVALID: &str = "invalid";
pub(super) const CLAIM_SCOPE_STRUCTURAL_HYGIENE: &str = "structural-hygiene-only";
pub(super) const RULE_DIRECTORY: &str = "tools/ast-grep/runtime-authority/rules";
pub(super) const RULE_FILE_EXTENSION: &str = "yml";
pub(super) const MAX_CONTENT_SOURCES: usize = 65_536;
pub(super) const NODE_STATE_POSITIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/positive/node_state_ambient_authority.rs";
pub(super) const NODE_STATE_NEGATIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/negative/node_state_capability_shell.rs";
pub(super) const NODE_STATE_CARRIED_NEGATIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/negative/node_state_carried_authority.rs";
pub(super) const POSITIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/positive/inventory_candidates.rs";
pub(super) const NEGATIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/negative/allowed_shell_effects.rs";
pub(super) const STORE_POSITIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/positive/store_ambient_filesystem_calls.rs";
pub(super) const STORE_NEGATIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/negative/store_capability_shells.rs";
pub(super) const TEST_WORKSPACE_POSITIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/positive/test_ambient_temp_workspace.rs";
pub(super) const TEST_WORKSPACE_NEGATIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/negative/test_capability_workspace.rs";
pub(super) const MATERIALIZATION_POSITIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/positive/materialization_ambient_output.rs";
pub(super) const MATERIALIZATION_NEGATIVE_FIXTURE_PATH: &str =
    "tools/ast-grep/runtime-authority/fixtures/negative/materialization_capability_shell.rs";

const REQUIRED_SURFACES: &[&str] = &[
    "core-runtime",
    "node-control",
    "effect-handlers",
    "plugin-host",
    "sealed-repro",
    "iroh-transport",
    "policy-evidence-gates",
    "operator-workflow",
    "local-store-adapters",
    "test-workspace-shells",
    "node-state-adapters",
    "filesystem-materializers",
];

const REQUIRED_INVENTORY_CATEGORIES: &[&str] = &[
    "ambient-filesystem",
    "ambient-process",
    "ambient-network",
    "ambient-clock",
    "ambient-random",
    "credential-access",
    "plugin-loading",
    "unsafe-hotspot",
    "panic-hotspot",
    "direct-authority-bypass",
];

pub(super) const REQUIRED_NON_CLAIMS: &[&str] = &[
    "not-runtime-authority-admission",
    "not-replay-correctness-proof",
    "not-sealed-repro-correctness-proof",
    "not-ucan-authorization-proof",
    "not-distributed-safety-proof",
    "not-release-readiness-proof",
];
