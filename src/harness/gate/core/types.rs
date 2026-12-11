pub(in super::super) type Cow<'a, T> = std::borrow::Cow<'a, T>;
pub(in super::super) type IoValue = preserves::IOValue;
pub(in super::super) type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
pub(in super::super) type Record<T> = preserves::Record<T>;
pub(in super::super) type Value<T> = preserves::Value<T>;
pub(in super::super) type MoltenError = crate::failures::Failure;
pub(in super::super) type Result<T> = crate::failures::Result<T>;

pub(in super::super) const DETERMINISTIC_REPLAY_VERIFY_SCHEMA: &str = crate::codec::DETERMINISTIC_REPLAY_VERIFY_SCHEMA;
pub(in super::super) const EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA: &str =
    crate::codec::EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA;
pub(in super::super) const HARNESS_GATE_RECEIPT_SCHEMA: &str = crate::codec::HARNESS_GATE_RECEIPT_SCHEMA;
pub(in super::super) const HARNESS_OBSERVATION_SCHEMA: &str = crate::codec::HARNESS_OBSERVATION_SCHEMA;
pub(in super::super) const HARNESS_REPORT_SCHEMA: &str = crate::codec::HARNESS_REPORT_SCHEMA;
pub(in super::super) const HARNESS_REPRO_VERIFY_RECEIPT_SCHEMA: &str =
    crate::codec::HARNESS_REPRO_VERIFY_RECEIPT_SCHEMA;

pub(in super::super) fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::codec::canonical_hash(value)
}

pub(in super::super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::codec::record(label, fields)
}

pub(in super::super) fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::codec::sequence(values)
}

pub(in super::super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::codec::string(value)
}

pub(in super::super) fn u64_value(value: u64) -> IoValue {
    crate::codec::u64_value(value)
}

pub(in super::super) fn validate_content_ref(value: &str) -> Result<()> {
    crate::codec::validate_content_ref(value)
}

pub(in super::super) fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::codec::value_to_iovalue(value)
}

pub(in super::super) const PASS_CHECKS: &[&str] = &[
    "report-schema",
    "effect-log",
    "budget",
    "explicit-budget-fixture",
    "no-default-resource-policy",
    "resource-policy-preflight",
    "nickel-resource-policy",
    "nickel-resource-export",
    "basalt-resource-receipt",
    "budget-usage-binding",
    "actor-registry",
    "explicit-actor-registry",
    "no-inferred-actors",
    "executor-boundary",
    "executor-preflight",
    "executor-kind-binding",
    "allowed-hostcall-binding",
    "no-unsupported-executor-fallback",
    "executor-conformance-suite-binding",
    "cross-kind-hostcall-conformance",
    "executor-execution-receipt-binding",
    "executor-output-ref-binding",
    "steel-executor-preflight",
    "steel-review-receipt-binding",
    "steel-vm-execution",
    "steel-resource-bounds",
    "adapter-executor-preflight",
    "remote-proxy-preflight",
    "wasm-executor-preflight",
    "wasm-inspection-receipt-binding",
    "wasm-execution-receipt-binding",
    "wasmtime-no-wasi",
    "wasm-fuel-memory-bounds",
    "wasm-abi-byte-bounds",
    "wasm-guest-memory-bounds",
    "wasm-preserves-abi-ready",
    "executor-hostcall-boundary",
    "hostcall-admission-binding",
    "hostcall-replay",
    "effect-handler-binding",
    "effect-handle-binding",
    "handle-not-authority",
    "hostcall-handle-replay",
    "no-ambient-executor-io",
    "admission-policy",
    "policy-preflight",
    "nickel-static-policy",
    "nickel-policy-source",
    "nickel-export-normalization",
    "basalt-policy-gate",
    "basalt-preflight-receipt",
    "basalt-receipt-binding",
    "steel-predicate-review",
    "explicit-capability-fixture",
    "no-implicit-authority",
    "capability-context",
    "capability-grants",
    "basalt-authority-receipt",
    "capability-proofset-binding",
    "ucan-verification-receipt-binding",
    "basalt-enforcement-receipt-binding",
    "grant-ref-binding",
    "derived-grant-ref-binding",
    "request-ref-binding",
    "fixture-authority-evidence-only",
    "authority-replay-evidence-only",
    "deny-without-capability",
    "authority-ref-binding",
    "admission-decisions",
    "deny-rollback",
    "denied-effect-suppression",
    "runtime-predicate-receipts",
    "assertion-visibility-predicate",
    "turn-commit-rollback-predicate",
    "observe-delivery-predicate",
    "chain-continuity",
    "chain-anchor-descent",
    "chain-checkpoint-freshness",
    "chain-predicate-receipts",
    "turn-journal-chains",
    "turn-journal-input-binding",
    "turn-journal-admission-binding",
    "turn-journal-state-binding",
    "turn-journal-no-global-head",
    "deterministic-replay",
];

pub(in super::super) const REQUIRED_KINDS: &[&str] = &[
    "executor-preflights",
    "executor-execution-receipts",
    "runtime-predicate-receipts",
    "policy",
    "policy-gate",
    "policy-nickel-source",
    "policy-nickel-export",
    "policy-basalt-preflight",
    "budget",
    "budget-gate",
    "budget-nickel-source",
    "budget-nickel-export",
    "budget-basalt-preflight",
    "capabilities",
    "capability-gate",
    "capability-authority-preflight",
    "ucan-proofset",
    "ucan-verification-receipts",
    "derived-grants",
    "basalt-enforcement-receipts",
    "authority-requests",
];

pub(in super::super) const REDACTION_KINDS: &[&str] = &["redaction-policy", "redaction-gate"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub artifact_kind: String,
    pub artifact_ref: String,
    pub report_ref: String,
    pub suite_ref: String,
    pub initial_state_hash: String,
    pub final_state_hash: String,
    pub replay_actual_report_ref: String,
    pub deterministic_replay_verify_ref: String,
    pub deterministic_replay_verify_value: IoValue,
    pub executor_preflights_ref: String,
    pub executor_execution_receipts_ref: String,
    pub runtime_predicate_receipts_ref: String,
    pub policy_ref: String,
    pub policy_gate_ref: String,
    pub policy_nickel_source_ref: String,
    pub policy_nickel_export_ref: String,
    pub policy_basalt_preflight_ref: String,
    pub budget_ref: String,
    pub budget_gate_ref: String,
    pub budget_nickel_source_ref: String,
    pub budget_nickel_export_ref: String,
    pub budget_basalt_preflight_ref: String,
    pub capability_ref: String,
    pub capability_gate_ref: String,
    pub capability_authority_preflight_ref: String,
    pub capability_proofset_ref: String,
    pub capability_ucan_verification_receipts_ref: String,
    pub capability_derived_grants_ref: String,
    pub capability_authority_receipts_ref: String,
    pub capability_request_refs_ref: String,
    pub redaction_policy_ref: Option<String>,
    pub redaction_gate_ref: Option<String>,
    pub observations: u64,
    pub actors: Vec<super::super::super::schema::ActorDecl>,
    pub budget: super::super::super::schema::BudgetEvidence,
    pub chain_evidence: ChainEvidence,
    pub turn_journals: TurnJournalEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainEvidence {
    pub link_ref: String,
    pub anchor_ref: String,
    pub verify_receipt_ref: String,
    pub checkpoint_ref: String,
    pub range_predicate_ref: String,
    pub predicate_receipt_refs: Vec<String>,
    pub link_value: IoValue,
    pub anchor_value: IoValue,
    pub verify_receipt_value: IoValue,
    pub checkpoint_value: IoValue,
    pub predicate_values: Vec<IoValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnJournalEvidence {
    pub aggregate_ref: String,
    pub journals: Vec<TurnJournalChainEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnJournalChainEvidence {
    pub actor_id: String,
    pub link_refs: Vec<String>,
    pub payload_refs: Vec<String>,
    pub verify_receipt_ref: String,
    pub predicate_receipt_refs: Vec<String>,
    pub link_values: Vec<IoValue>,
    pub verify_receipt_value: IoValue,
    pub predicate_values: Vec<IoValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub receipt_ref: String,
    pub decision: String,
    pub artifact_kind: String,
    pub artifact_ref: String,
    pub report_ref: String,
    pub suite_ref: String,
    pub final_state_hash: String,
    pub checks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReproVerifyReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub bundle_ref: String,
    pub report_ref: String,
    pub suite_ref: String,
    pub gate_receipt_ref: String,
    pub checks: Vec<String>,
}
